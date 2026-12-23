use crate::bitboard::*;
use crate::board::{enemy, Board};
use crate::eval::piece_value;
use crate::movegen::*;
use crate::search::{Searcher, MATE};
use std::collections::HashMap;
use std::fs;
use std::io::Write;

// =====================================================================
// PGN parsing
// =====================================================================

pub struct Game {
    pub white: String,
    pub black: String,
    pub result: String,
    pub start: Board,
    pub moves: Vec<String>, // SAN tokens
}

/// Remove {comments} and (variations); chess.com puts [%clk ...] in comments.
fn strip_comments(s: &str) -> String {
    let (mut out, mut brace, mut depth) = (String::new(), false, 0);
    for ch in s.chars() {
        if brace {
            if ch == '}' { brace = false; }
            continue;
        }
        match ch {
            '{' => brace = true,
            '(' => depth += 1,
            ')' => { if depth > 0 { depth -= 1; } }
            _ => if depth == 0 { out.push(ch); },
        }
    }
    out
}

pub fn parse_pgn(text: &str) -> Result<Game, String> {
    let mut tags: HashMap<String, String> = HashMap::new();
    let mut movetext = String::new();

    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if !movetext.trim().is_empty() { break; } // second game in file: ignore
            if let Some((k, v)) = t[1..t.len() - 1].split_once(' ') {
                tags.insert(k.to_string(), v.trim().trim_matches('"').to_string());
            }
        } else {
            movetext.push_str(t);
            movetext.push(' ');
        }
    }

    let mut moves = Vec::new();
    for tok in strip_comments(&movetext).split_whitespace() {
        if matches!(tok, "1-0" | "0-1" | "1/2-1/2" | "*") || tok.starts_with('$') {
            continue;
        }
        // "12." / "12..." / "12.e4" -> keep whatever follows the last dot
        let san = match tok.rfind('.') { Some(i) => &tok[i + 1..], None => tok };
        if !san.is_empty() {
            moves.push(san.to_string());
        }
    }

    let start = match tags.get("FEN") {
        Some(f) => Board::from_fen(f)?,
        None => Board::startpos(),
    };
    let get = |k: &str| tags.get(k).cloned().unwrap_or_else(|| "?".to_string());
    Ok(Game { white: get("White"), black: get("Black"), result: get("Result"), start, moves })
}

// =====================================================================
// SAN: parsing and writing
// =====================================================================

fn piece_of(c: char) -> Option<PieceType> {
    Some(match c {
        'N' => PieceType::Knight, 'B' => PieceType::Bishop, 'R' => PieceType::Rook,
        'Q' => PieceType::Queen,  'K' => PieceType::King,   _ => return None,
    })
}

pub fn parse_san(b: &Board, san: &str) -> Option<Move> {
    let s: String = san.chars().filter(|c| !"+#!?".contains(*c)).collect();
    let legal = b.legal_moves();

    if s == "O-O" || s == "0-0" {
        return legal.iter().copied().find(|m| m.flags() == KING_CASTLE);
    }
    if s == "O-O-O" || s == "0-0-0" {
        return legal.iter().copied().find(|m| m.flags() == QUEEN_CASTLE);
    }

    let mut ch: Vec<char> = s.chars().collect();
    let mut promo = None;
    if ch.len() >= 2 && ch[ch.len() - 2] == '=' {
        promo = piece_of(ch[ch.len() - 1]);
        ch.truncate(ch.len() - 2);
    } else if ch.len() >= 3 && ch[ch.len() - 2].is_ascii_digit() {
        if let Some(p) = piece_of(ch[ch.len() - 1]) { // "e8Q"
            promo = Some(p);
            ch.pop();
        }
    }

    let piece = match ch.first().and_then(|&c| piece_of(c)) {
        Some(p) => { ch.remove(0); p }
        None => PieceType::Pawn,
    };
    if ch.len() < 2 { return None; }
    let (f, r) = (ch[ch.len() - 2], ch[ch.len() - 1]);
    if !('a'..='h').contains(&f) || !('1'..='8').contains(&r) { return None; }
    let to = Square((r as u8 - b'1') * 8 + (f as u8 - b'a'));

    let mut dfile = None;
    let mut drank = None;
    for &c in &ch[..ch.len() - 2] {
        if ('a'..='h').contains(&c) { dfile = Some(c as u8 - b'a'); }
        if ('1'..='8').contains(&c) { drank = Some(c as u8 - b'1'); }
    }

    for &m in legal.iter() {
        if m.to() != to || m.flags() == KING_CASTLE || m.flags() == QUEEN_CASTLE { continue; }
        match b.piece_at(m.from()) { Some((_, p)) if p == piece => {}, _ => continue }
        if m.is_promotion() != promo.is_some() { continue; }
        if let Some(p) = promo { if m.promo_piece() != p { continue; } }
        if let Some(x) = dfile { if m.from().0 % 8 != x { continue; } }
        if let Some(x) = drank { if m.from().0 / 8 != x { continue; } }
        return Some(m);
    }
    None
}

pub fn to_san(b: &Board, m: Move) -> String {
    let mut s = String::new();
    let (_, pt) = b.piece_at(m.from()).expect("no piece");
    let file = |sq: Square| (b'a' + sq.0 % 8) as char;
    let rank = |sq: Square| (b'1' + sq.0 / 8) as char;

    if m.flags() == KING_CASTLE {
        s.push_str("O-O");
    } else if m.flags() == QUEEN_CASTLE {
        s.push_str("O-O-O");
    } else {
        if pt == PieceType::Pawn {
            if m.is_capture() { s.push(file(m.from())); s.push('x'); }
        } else {
            s.push(match pt {
                PieceType::Knight => 'N', PieceType::Bishop => 'B',
                PieceType::Rook => 'R', PieceType::Queen => 'Q', _ => 'K',
            });
            let (mut ambiguous, mut same_file, mut same_rank) = (false, false, false);
            for &o in b.legal_moves().iter() {
                if o == m || o.to() != m.to() { continue; }
                if b.piece_at(o.from()).map(|(_, p)| p) != Some(pt) { continue; }
                ambiguous = true;
                if o.from().0 % 8 == m.from().0 % 8 { same_file = true; }
                if o.from().0 / 8 == m.from().0 / 8 { same_rank = true; }
            }
            if ambiguous {
                if !same_file { s.push(file(m.from())); }
                else if !same_rank { s.push(rank(m.from())); }
                else { s.push(file(m.from())); s.push(rank(m.from())); }
            }
            if m.is_capture() { s.push('x'); }
        }
        s.push(file(m.to()));
        s.push(rank(m.to()));
        if m.is_promotion() {
            s.push('=');
            s.push(match m.promo_piece() {
                PieceType::Knight => 'N', PieceType::Bishop => 'B',
                PieceType::Rook => 'R', _ => 'Q',
            });
        }
    }

    let mut n = *b;
    n.make_move(m);
    if n.king_attacked(n.side_to_move) {
        s.push(if n.legal_moves().len() == 0 { '#' } else { '+' });
    }
    s
}

// =====================================================================
// Scoring helpers
// =====================================================================

/// Centipawns -> expected score (0.0 .. 1.0). Same curve Lichess uses.
fn win_prob(cp: i32) -> f64 {
    let cp = cp.clamp(-1500, 1500) as f64;
    1.0 / (1.0 + (-0.003_682_08 * cp).exp())
}

fn fmt_eval(cp: i32) -> String {
    if cp.abs() > MATE - 100 {
        let n = (MATE - cp.abs() + 1) / 2;
        format!("{}M{n}", if cp > 0 { "+" } else { "-" })
    } else {
        format!("{:+.2}", cp as f64 / 100.0)
    }
}

fn material(b: &Board, c: usize) -> i32 {
    (0..5).map(|pt| (b.pieces[pt] & b.colors[c]).count() as i32 * piece_value(pt)).sum()
}

fn balance(b: &Board, us: usize) -> i32 {
    material(b, us) - material(b, 1 - us)
}

/// Does this move give up real material, even after we get our best recapture?
/// Looks 3 plies: our move, their capture, our capture.
fn is_sacrifice(before: &Board, m: Move) -> bool {
    let us = before.side_to_move as usize;
    let base = balance(before, us);
    let mut after = *before;
    after.make_move(m);

    let mut worst = balance(&after, us);
    for &r in after.legal_moves().iter() {
        if !r.is_capture() { continue; }
        let mut n = after;
        n.make_move(r);
        let mut best_rec = balance(&n, us);
        for &q in n.legal_moves().iter() {
            if q.is_capture() {
                let mut k = n;
                k.make_move(q);
                best_rec = best_rec.max(balance(&k, us));
            }
        }
        worst = worst.min(best_rec);
    }
    worst < base - 200
}

// =====================================================================
// Classification
// =====================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class { Brilliant, Great, Best, Excellent, Good, Book, Inaccuracy, Mistake, Blunder }

const CLASSES: [(Class, &str); 9] = [
    (Class::Brilliant, "Brilliant !!"), (Class::Great, "Great !"), (Class::Best, "Best"),
    (Class::Excellent, "Excellent"), (Class::Good, "Good"), (Class::Book, "Book"),
    (Class::Inaccuracy, "Inaccuracy ?!"), (Class::Mistake, "Mistake ?"), (Class::Blunder, "Blunder ??"),
];

fn class_name(c: Class) -> &'static str {
    CLASSES.iter().find(|(k, _)| *k == c).unwrap().1
}

fn classify(loss: f64, best: bool, brilliant: bool, great: bool, book: bool) -> Class {
    if brilliant { Class::Brilliant }
    else if book && loss < 0.03 { Class::Book }
    else if great { Class::Great }
    else if best { Class::Best }
    else if loss < 0.02 { Class::Excellent }
    else if loss < 0.05 { Class::Good }
    else if loss < 0.10 { Class::Inaccuracy }
    else if loss < 0.20 { Class::Mistake }
    else { Class::Blunder }
}

/// Lichess's accuracy formula, using win-probability loss in percent.
fn move_accuracy(loss: f64) -> f64 {
    (103.1668 * (-0.04354 * loss * 100.0).exp() - 3.1669).clamp(0.0, 100.0)
}

// =====================================================================
// The analysis itself
// =====================================================================

/// Returns (best move, score from the side to move's point of view).
fn search_pos(s: &mut Searcher, b: &Board, ms: u64) -> (Option<Move>, i32) {
    let n = b.legal_moves().len();
    if n == 0 {
        return (None, if b.king_attacked(b.side_to_move) { -MATE } else { 0 });
    }
    s.exclude = None;
    let t = if n == 1 { ms / 5 } else { ms }; // forced move: don't waste time
    let m = s.think(b, 64, Some(t.max(20)));
    (m, s.score)
}

struct MoveReport {
    mover: usize,
    label: String,
    san: String,
    class: Class,
    loss: f64,
    eval_white: i32,
    best_san: Option<String>,
}

pub fn analyze_file(path: &str, ms: u64) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let game = parse_pgn(&text)?;

    // Replay the game
    let mut boards = vec![game.start];
    let mut played: Vec<Move> = Vec::new();
    for san in &game.moves {
        let b = *boards.last().unwrap();
        let m = parse_san(&b, san)
            .ok_or_else(|| format!("could not parse move '{san}' (ply {})", played.len() + 1))?;
        let mut n = b;
        n.make_move(m);
        played.push(m);
        boards.push(n);
    }
    if played.is_empty() { return Err("no moves found in PGN".into()); }

    let mut s = Searcher::new();
    s.quiet = true;

    // Pass 1: search every position once
    let mut evals: Vec<(Option<Move>, i32)> = Vec::new();
    for (i, b) in boards.iter().enumerate() {
        eprint!("\rSearching position {}/{}   ", i + 1, boards.len());
        std::io::stderr().flush().ok();
        evals.push(search_pos(&mut s, b, ms));
    }
    eprintln!();

    // Pass 2: judge each move
    let mut reports = Vec::new();
    for i in 0..played.len() {
        let b = &boards[i];
        let m = played[i];
        let mover = b.side_to_move as usize;
        let (best_move, s_before) = evals[i];
        let s_after_mover = -evals[i + 1].1; // opponent's eval flipped to mover's view

        let is_best = best_move == Some(m);
        let wp_before = win_prob(s_before);
        let wp_after = win_prob(s_after_mover);
        let loss = if is_best { 0.0 } else { (wp_before - wp_after).max(0.0) };
        let is_best = is_best || loss < 0.005;

        let brilliant = loss < 0.02
            && wp_before < 0.85
            && wp_after > 0.45
            && !m.is_promotion()
            && is_sacrifice(b, m);

        // "Great" = the only good move: ban it and see how bad the alternative is
        let mut great = false;
        if is_best && !brilliant && s_before.abs() < 400 && b.legal_moves().len() > 1 && i >= 10 {
            s.exclude = Some(m);
            if s.think(b, 64, Some((ms / 2).max(20))).is_some() {
                great = wp_before - win_prob(s.score) >= 0.15;
            }
            s.exclude = None;
        }

        let class = classify(loss, is_best, brilliant, great, i < 10);
        let eval_white = if mover == 0 { s_after_mover } else { -s_after_mover };
        let label = if mover == 0 { format!("{}.", b.fullmove) } else { format!("{}...", b.fullmove) };
        let best_san = match (is_best, best_move) {
            (false, Some(bm)) => Some(to_san(b, bm)),
            _ => None,
        };
        reports.push(MoveReport { mover, label, san: to_san(b, m), class, loss, eval_white, best_san });
    }

    // Output
    println!("\n{} vs {}   Result: {}   ({} ms per position)\n", game.white, game.black, game.result, ms);
    println!("{:<7} {:<9} {:>6}  {:<14} {}", "Move", "Played", "Eval", "Rating", "Better was");
    println!("{}", "-".repeat(60));
    for r in &reports {
        let note = match (&r.best_san, r.class) {
            (Some(bs), Class::Inaccuracy | Class::Mistake | Class::Blunder) =>
                format!("{bs}  (-{:.0}% win chance)", r.loss * 100.0),
            _ => String::new(),
        };
        println!("{:<7} {:<9} {:>6}  {:<14} {}", r.label, r.san, fmt_eval(r.eval_white), class_name(r.class), note);
    }

    // Summary
    let mut counts = [[0u32; 9]; 2];
    let mut acc = [0.0f64; 2];
    let mut n = [0u32; 2];
    for r in &reports {
        let idx = CLASSES.iter().position(|(k, _)| *k == r.class).unwrap();
        counts[r.mover][idx] += 1;
        acc[r.mover] += move_accuracy(r.loss);
        n[r.mover] += 1;
    }
    println!("\n{:<16} {:>12} {:>12}", "", "White", "Black");
    println!("{:<16} {:>11.1}% {:>11.1}%", "Accuracy",
        acc[0] / n[0].max(1) as f64, acc[1] / n[1].max(1) as f64);
    for (idx, (_, name)) in CLASSES.iter().enumerate() {
        println!("{:<16} {:>12} {:>12}", name, counts[0][idx], counts[1][idx]);
    }
    let _ = enemy; // (kept imported for future use)
    Ok(())
}
