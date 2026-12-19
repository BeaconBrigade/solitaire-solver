use std::{
    env,
    fmt::Write,
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read},
    str::FromStr,
    time::{Duration, Instant},
};

use rand::{rngs::StdRng, SeedableRng};
use solitaire_game::{deck::Deck, kplus::KPlusSolitaire};
use solitaire_solver::{
    greedy::GreedySolver,
    heuristic::{h1, h2},
    multistage_nested_rollout::MultistageNestedRolloutSolver,
    nested_rollout::NestedRolloutSolver,
    Solution, Solver,
};

fn main() {
    let mut args = env::args();

    let Some(command) = args.nth(1) else {
        print_help();
        return;
    };

    match command.as_str() {
        "solve" => {
            let Some(method) = args.next() else {
                print_no_method();
                return;
            };
            let Some(path) = args.next() else {
                print_no_path();
                return;
            };
            let mut buf = String::new();
            if path.as_str() == "-" {
                io::stdin().read_to_string(&mut buf).expect("reading stdin");
            } else {
                let Ok(mut f) = File::open(&path) else {
                    print_path_not_found(&path);
                    return;
                };
                f.read_to_string(&mut buf).expect("reading file");
            }
            let mut arg = args.next();
            let json = matches!(arg.as_deref(), Some("-j") | Some("--json"));
            let mut n = None;
            if method == "nested" || method == "multistage" {
                if json {
                    arg = args.next();
                }
                n = arg.as_deref().and_then(|s| {
                    s.split(',')
                        .map(|s| usize::from_str(s).ok())
                        .collect::<Option<Vec<usize>>>()
                });
            }
            solve(buf, method, json, n);
        }
        "random" => gen_random(args.next()),
        "verify" => {
            let Some(deck_path) = args.next() else {
                print_no_path();
                return;
            };
            let Some(solution_path) = args.next() else {
                print_no_path();
                return;
            };
            let mut buf = String::new();
            let mut deck_buf = String::new();
            let mut solution_buf = String::new();
            if deck_path.as_str() == "-" && solution_path == "-" {
                io::stdin().read_to_string(&mut buf).expect("reading stdin");
                let Some((deck, sol)) = buf.split_once("\n\n") else {
                    println!("error: can't find deck and solution. should be split by blank line with deck first.");
                    return;
                };
                writeln!(&mut deck_buf, "{deck}").unwrap();
                solution_buf.push_str(sol);
            } else if deck_path.as_str() == "-" {
                io::stdin()
                    .read_to_string(&mut deck_buf)
                    .expect("reading stdin");
                let Ok(mut f) = File::open(&solution_path) else {
                    print_path_not_found(&solution_path);
                    return;
                };
                f.read_to_string(&mut solution_buf)
                    .expect("reading solution file");
            } else if solution_path == "-" {
                io::stdin()
                    .read_to_string(&mut solution_buf)
                    .expect("reading stdin");
                let Ok(mut f) = File::open(&deck_path) else {
                    print_path_not_found(&deck_path);
                    return;
                };
                f.read_to_string(&mut deck_buf).expect("reading deck file");
            } else {
                let Ok(mut f) = File::open(&deck_path) else {
                    print_path_not_found(&deck_path);
                    return;
                };
                f.read_to_string(&mut deck_buf).expect("reading deck file");
                let Ok(mut f) = File::open(&solution_path) else {
                    print_path_not_found(&solution_path);
                    return;
                };
                f.read_to_string(&mut solution_buf)
                    .expect("reading solution file");
            }
            verify(deck_buf, solution_buf);
        }
        _ => print_help(),
    }
}

fn solve(deck: String, method: String, json: bool, n: Option<Vec<usize>>) {
    let game = KPlusSolitaire::with_deck(Deck::from_str(&deck).unwrap());

    let (now, sol) = match method.to_lowercase().as_str() {
        "greedy" => {
            let now = Instant::now();
            (now, GreedySolver::default().play_game(game))
        }
        "nested" => {
            let now = Instant::now();
            let depth = n.unwrap_or(vec![1])[0];
            (now, NestedRolloutSolver::new(50_000, depth).play_game(game))
        }
        "multistage" => {
            let now = Instant::now();
            let res = if let Some(n) = n {
                if n.len() > 1 {
                    MultistageNestedRolloutSolver::new(50_000, [n[0], n[1]], [h1, h2])
                        .play_game(game)
                } else {
                    MultistageNestedRolloutSolver::new(50_000, [n[0]], [h2]).play_game(game)
                }
            } else {
                MultistageNestedRolloutSolver::new(50_000, [1, 1], [h1, h2]).play_game(game)
            };
            (now, res)
        }
        _ => {
            print_method_not_found();
            return;
        }
    };
    let elapsed = now.elapsed();

    if json {
        let j = solution_to_json(sol, elapsed);
        println!("{}", j);
    } else if let Some(sol) = sol {
        println!("Solution found in {:?}", elapsed);
        println!("{sol:?}");
    } else {
        println!("No solution found in {:?}", elapsed);
    }
}

fn verify(deck_buf: String, solution_buf: String) {
    let mut game = KPlusSolitaire::with_deck(Deck::from_str(&deck_buf).unwrap());
    let solution: Solution = serde_json::from_str(&solution_buf).unwrap();

    for action in solution.moves {
        game.do_move_and_sort(action);
    }

    if game.state.is_win() {
        println!("{{\"valid\": true, \"error\": \"\"}}");
    } else {
        println!("{{\"valid\": false, \"error\": \"{:?}\"}}", game.state);
    }
}

fn solution_to_json(sol: Option<Solution>, elapsed: Duration) -> String {
    format!(
        "{{
    \"success\": {},
    \"time_micro\": \"{}\",
    \"actions\": {}
}}",
        sol.is_some(),
        elapsed.as_micros(),
        sol.and_then(|s| serde_json::to_string(&s).ok())
            .unwrap_or_else(|| "{}".to_string())
    )
}

fn print_help() {
    println!(
        "interface to solve solitaire puzzles on the command line and report statistics on solving"
    );
    println!("\tusage:\t{} <command> [opts]", env::args().next().unwrap());
    println!();
    println!("Available commands:");
    println!("\tsolve <method> <path> [-j | --json] [n]: solve a puzzle located at <path> using <method> (use - for stdin) use -j for json structured output");
    println!("\t\tavailable methods: greedy, nested, multistage");
    println!("\t\tn: level of nesting for applicable solvers (comma separated list of length two for multistage)");
    println!("\tverify <path> <solution-path>: apply moves from to a state and verify if they solve the puzzle");
    println!("\trandom: <seed> generate a random deck seed");
    println!("\thelp: print out this help message");
}

fn gen_random(seed: Option<String>) {
    let rng = match seed {
        Some(s) => {
            let mut hasher = DefaultHasher::new();
            s.hash(&mut hasher);
            StdRng::seed_from_u64(hasher.finish())
        }
        None => StdRng::from_entropy(),
    };
    let deck = Deck::new_with_rng(rng);
    println!("{deck}");
}

fn print_no_path() {
    println!("error: path is missing");
}

fn print_no_method() {
    println!(
        "usage:\t{} solve <method> <path> [-j | --json] [n]",
        env::args().next().unwrap()
    );
    println!("error: method is missing");
}

fn print_method_not_found() {
    println!(
        "usage:\t{} solve <method> <path> [-j | --json] [n]",
        env::args().next().unwrap()
    );
    println!("error: method is missing");
    println!("available methods: greedy, nested, multistage");
}

fn print_path_not_found(path: &str) {
    println!("error: could not read file: {path}");
}
