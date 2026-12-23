mod analysis;
mod bitboard;
mod board;
mod eval;
mod magics;
mod movegen;
mod perft;
mod search;

use board::Board;
use search::Searcher;
use std::io::{self, Write};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "analyze" {
        let ms = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(300);
        if let Err(e) = analysis::analyze_file(&args[2], ms) {
            eprintln!("error: {e}");
        }
        return;
    }
    play();
}

fn play() {
    let mut b = Board::startpos();
    loop {
        println!("{b}");
        if b.legal_moves().len() == 0 {
            println!("{}", if b.king_attacked(b.side_to_move) { "Checkmate!" } else { "Stalemate." });
            break;
        }
        if b.side_to_move == bitboard::Color::White {
            print!("Your move (e.g. e2e4, or 'quit'): ");
            io::stdout().flush().unwrap();
            let mut line = String::new();
            io::stdin().read_line(&mut line).unwrap();
            let line = line.trim();
            if line == "quit" { break; }
            if let Err(e) = b.make_move_uci(line) { println!("{e}"); }
        } else {
            let mut s = Searcher::new();
            let m = s.think(&b, 64, Some(2000)).unwrap();
            println!("Engine plays {} (score {})", m.to_uci(), s.score);
            b.make_move(m);
        }
    }
}
