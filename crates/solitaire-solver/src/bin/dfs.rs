//! Exhaustive DFS checker: determines winnability of a deck with the current
//! move generation.

use std::{
    collections::HashSet,
    env, fs,
    io::Read,
    str::FromStr,
    time::{Duration, Instant},
};

use lru::LruCache;
use solitaire_game::{
    deck::Deck,
    kplus::{action::Action, state::State, KPlusSolitaire},
};
use solitaire_solver::move_generation::{apply_all_dominances, generate_moves};
use solitaire_solver::RootPath;
use std::num::NonZeroUsize;

fn main() {
    let path = env::args().nth(1).expect("usage: dfs <deck path>");
    let use_dom = env::var_os("DFS_DOM").is_some();
    let mut buf = String::new();
    if path == "-" {
        std::io::stdin().read_to_string(&mut buf).unwrap();
    } else {
        fs::File::open(&path)
            .unwrap()
            .read_to_string(&mut buf)
            .unwrap();
    }
    let game = KPlusSolitaire::with_deck(Deck::from_str(&buf).unwrap());

    let start = Instant::now();
    let limit = Duration::from_secs(
        env::args()
            .nth(2)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(120),
    );

    let mut visited: HashSet<_> = HashSet::new();
    let mut move_cache = LruCache::new(NonZeroUsize::new(50_000).unwrap());

    // if dominances are turned off we skip them.
    // also since dfs doesn't use RootPath, we don't have to write RootPath::new
    // in the main loop.
    fn apply_dominances_if_we_care(
        state: &State,
        use_dom: bool,
        move_cache: &mut LruCache<State, Vec<Action>>,
    ) -> State {
        if !use_dom {
            return *state;
        }
        let mut rp = RootPath::new();
        apply_all_dominances(&mut rp, *state, move_cache)
    }

    let root = apply_dominances_if_we_care(&game.state, use_dom, &mut move_cache);
    visited.insert(root);
    let mut stack: Vec<(State, Vec<usize>)> = Vec::new();
    let moves = generate_moves(&root);
    stack.push((root, (0..moves.len()).collect()));

    // iterative DFS over the tree, tracking per-node child pointers
    let mut path_actions: Vec<Action> = Vec::new();
    let mut found: Option<Vec<Action>> = None;
    let mut nodes = 0usize;

    'search: while let Some((state, remaining)) = stack.last_mut() {
        if start.elapsed() > limit {
            break 'search;
        }
        let Some(next_i) = remaining.pop() else {
            // exhausted this node
            stack.pop();
            path_actions.pop();
            continue;
        };
        let state = apply_dominances_if_we_care(&state, use_dom, &mut move_cache);
        let moves = generate_moves(&state);
        let action = moves[next_i];
        nodes += 1;
        let new = state.apply_and_sort(action);
        // skip broken moves
        if new == state {
            continue;
        }
        let new = apply_dominances_if_we_care(&new, use_dom, &mut move_cache);
        if new.is_win() {
            path_actions.push(action);
            found = Some(path_actions.clone());
            break 'search;
        }
        if visited.contains(&new) {
            continue;
        }
        visited.insert(new);
        let new_moves = generate_moves(&new);
        path_actions.push(action);
        stack.push((new, (0..new_moves.len()).rev().collect()));
    }

    match found {
        Some(sol) => println!(
            "WINNABLE: {} moves, {} nodes visited, {:?}",
            sol.len(),
            nodes,
            start.elapsed()
        ),
        None => println!(
            "no solution found (nodes {}, visited {}, {:?}){}",
            nodes,
            visited.len(),
            start.elapsed(),
            if start.elapsed() < limit {
                " EXHAUSTED"
            } else {
                " TIMEOUT"
            }
        ),
    }
}
