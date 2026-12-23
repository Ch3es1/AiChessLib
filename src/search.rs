use crate::bitboard::*;
use crate::board::Board;
use crate::eval::{evaluate, piece_value};
use crate::movegen::*;
use std::time::{Duration, Instant};

const INF: i32 = 1_000_000;
pub const MATE: i32 = 100_000;

pub struct Searcher {
    pub nodes: u64,
    pub score: i32,
    pub quiet: bool,
    pub exclude: Option<Move>,
    start: Instant,
    limit: Option<Duration>,
    stopped: bool,
    killers: [[Move; 2]; 64],
}

/// Null-move pruning is unsafe in zugzwang-prone endings (only king + pawns).
fn has_pieces(b: &Board) -> bool {
    let us = b.colors[b.side_to_move as usize];
    let minors_majors = b.pieces[1] | b.pieces[2] | b.pieces[3] | b.pieces[4];
    (minors_majors & us).0 != 0
}

impl Searcher {
    pub fn new() -> Self {
        Searcher {
            nodes: 0,
            score: 0,
            quiet: false,
            exclude: None,
            start: Instant::now(),
            limit: None,
            stopped: false,
            killers: [[Move(0); 2]; 64],
        }
    }

    fn out_of_time(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        if self.nodes & 2047 == 0 {
            if let Some(l) = self.limit {
                if self.start.elapsed() >= l {
                    self.stopped = true;
                }
            }
        }
        self.stopped
    }

    /// Captures (MVV-LVA) > promotions > killer moves > other quiet moves.
    fn order_moves(&self, b: &Board, list: &MoveList, ply: i32) -> Vec<Move> {
        let mut scored: Vec<(i32, Move)> = list
            .iter()
            .map(|&m| {
                let mut s = 0;
                if m.is_capture() {
                    let victim = if m.flags() == EP {
                        0
                    } else {
                        b.piece_at(m.to()).map(|(_, p)| p as usize).unwrap_or(0)
                    };
                    let attacker = b.piece_at(m.from()).map(|(_, p)| p as usize).unwrap_or(0);
                    s += 10 * piece_value(victim) - piece_value(attacker) + 10_000;
                } else if (0..64).contains(&ply) {
                    let k = &self.killers[ply as usize];
                    if m == k[0] { s += 9_000; } else if m == k[1] { s += 8_500; }
                }
                if m.is_promotion() {
                    s += 8_000;
                }
                (s, m)
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.into_iter().map(|(_, m)| m).collect()
    }

    fn quiesce(&mut self, b: &Board, mut alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        if self.out_of_time() {
            return 0;
        }
        let stand_pat = evaluate(b);
        if stand_pat >= beta {
            return beta;
        }
        alpha = alpha.max(stand_pat);

        let moves = b.legal_moves();
        for m in self.order_moves(b, &moves, -1) {
            if !m.is_capture() && !m.is_promotion() {
                continue;
            }
            let mut next = *b;
            next.make_move(m);
            let score = -self.quiesce(&next, -beta, -alpha);
            if self.stopped {
                return 0;
            }
            if score >= beta {
                return beta;
            }
            alpha = alpha.max(score);
        }
        alpha
    }

    fn negamax(
        &mut self, b: &Board, mut depth: i32, ply: i32,
        mut alpha: i32, beta: i32, allow_null: bool,
    ) -> i32 {
        let in_check = b.king_attacked(b.side_to_move);
        if in_check {
            depth += 1; // check extension
        }
        if depth <= 0 {
            return self.quiesce(b, alpha, beta);
        }
        self.nodes += 1;
        if self.out_of_time() {
            return 0;
        }
        if b.halfmove >= 100 {
            return 0;
        }

        let moves = b.legal_moves();
        if moves.len() == 0 {
            return if in_check { -MATE + ply } else { 0 };
        }

        // Null-move pruning: if we pass and are STILL >= beta, prune.
        if allow_null && !in_check && depth >= 3 && has_pieces(b) {
            let mut n = *b;
            n.make_null_move();
            let score = -self.negamax(&n, depth - 3, ply + 1, -beta, -beta + 1, false);
            if self.stopped {
                return 0;
            }
            if score >= beta {
                return beta;
            }
        }

        let mut searched = 0;
        for m in self.order_moves(b, &moves, ply) {
            let quiet = !m.is_capture() && !m.is_promotion();
            let mut next = *b;
            next.make_move(m);

            let mut score;
            if searched == 0 {
                // First move: full window (principal variation)
                score = -self.negamax(&next, depth - 1, ply + 1, -beta, -alpha, true);
            } else {
                // Late quiet moves get reduced (LMR), then a null-window search (PVS)
                let reduce = if searched >= 4 && depth >= 3 && quiet && !in_check { 1 } else { 0 };
                score = -self.negamax(&next, depth - 1 - reduce, ply + 1, -alpha - 1, -alpha, true);
                if score > alpha && reduce > 0 {
                    score = -self.negamax(&next, depth - 1, ply + 1, -alpha - 1, -alpha, true);
                }
                if score > alpha && score < beta {
                    score = -self.negamax(&next, depth - 1, ply + 1, -beta, -alpha, true);
                }
            }
            if self.stopped {
                return 0;
            }
            searched += 1;

            if score >= beta {
                if quiet && (0..64).contains(&ply) {
                    let k = &mut self.killers[ply as usize];
                    if k[0] != m {
                        k[1] = k[0];
                        k[0] = m;
                    }
                }
                return beta;
            }
            alpha = alpha.max(score);
        }
        alpha
    }

    /// Iterative deepening. `ms` = time budget in milliseconds (None = depth only).
    pub fn think(&mut self, b: &Board, max_depth: i32, ms: Option<u64>) -> Option<Move> {
        self.start = Instant::now();
        self.limit = ms.map(Duration::from_millis);
        self.stopped = false;
        self.nodes = 0;
        self.killers = [[Move(0); 2]; 64];

        let mut root_moves = self.order_moves(b, &b.legal_moves(), 0);
        if let Some(x) = self.exclude {
            root_moves.retain(|&m| m != x);
        }
        let mut best = root_moves.first().copied(); // fallback: never return nothing

        for depth in 1..=max_depth {
            let mut alpha = -INF;
            let mut iter_best: Option<(Move, i32)> = None;

            for &m in &root_moves {
                let mut next = *b;
                next.make_move(m);
                let score = -self.negamax(&next, depth - 1, 1, -INF, -alpha, true);
                if self.stopped {
                    break;
                }
                if iter_best.map_or(true, |(_, s)| score > s) {
                    iter_best = Some((m, score));
                }
                alpha = alpha.max(score);
            }
            if self.stopped {
                break; // discard the unfinished iteration
            }

            let (m, score) = iter_best?;
            best = Some(m);
            self.score = score;
            // Search the best move first next iteration
            if let Some(i) = root_moves.iter().position(|&x| x == m) {
                root_moves.remove(i);
                root_moves.insert(0, m);
            }
            if !self.quiet {
                println!(
                    "info depth {depth} score cp {score} nodes {} time {} pv {}",
                    self.nodes, self.start.elapsed().as_millis(), m.to_uci()
                );
            }
            if score.abs() > MATE - 100 {
                break; // forced mate found
            }
        }
        best
    }
}
