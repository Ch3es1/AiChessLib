use crate::board::Board;

pub fn perft(board: &Board, depth: u8) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = board.legal_moves();
    if depth == 1 {
        return moves.len() as u64; // bulk counting
    }
    let mut nodes = 0;
    for &m in moves.iter() {
        let mut next = *board;
        next.make_move(m);
        nodes += perft(&next, depth - 1);
    }
    nodes
}

/// Node count per root move: compare against Stockfish's `go perft N`
pub fn perft_divide(board: &Board, depth: u8) -> u64 {
    let mut total = 0;
    for &m in board.legal_moves().iter() {
        let mut next = *board;
        next.make_move(m);
        let n = perft(&next, depth - 1);
        println!("{}: {}", m.to_uci(), n);
        total += n;
    }
    println!("\nTotal: {total}");
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(fen: &str, expected: &[u64]) {
        let b = Board::from_fen(fen).unwrap();
        for (i, &n) in expected.iter().enumerate() {
            let depth = (i + 1) as u8;
            assert_eq!(perft(&b, depth), n, "wrong at depth {depth} for {fen}");
        }
    }

    #[test]
    fn startpos() {
        check(Board::START_FEN, &[20, 400, 8_902, 197_281, 4_865_609]);
    }

    #[test]
    fn kiwipete() {
        check(
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            &[48, 2_039, 97_862, 4_085_603],
        );
    }

    #[test]
    fn position3_endgame_and_en_passant() {
        check("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", &[14, 191, 2_812, 43_238, 674_624]);
    }

    #[test]
    fn position4_promotions() {
        check(
            "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
            &[6, 264, 9_467, 422_333],
        );
    }

    #[test]
    fn position5() {
        check("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8", &[44, 1_486, 62_379, 2_103_487]);
    }
}
