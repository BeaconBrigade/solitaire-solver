use std::{array, num::NonZeroUsize};

use lru::LruCache;
use solitaire_game::kplus::{action::Action, state::State};

use crate::{
    greedy::GreedySolver,
    move_generation::{apply_all_dominances, generate_moves},
    Eval, RootPath, Solver,
};

pub struct MultistageNestedRolloutSolver<const N: usize> {
    eval_caches: [Vec<LruCache<State, Eval>>; N],
    heuristics: [fn(&State, &[Action]) -> isize; N],
    move_cache: LruCache<State, Vec<Action>>,
    max_depth: [usize; N],
    greedys: [GreedySolver; N],
}

impl<const N: usize> MultistageNestedRolloutSolver<N> {
    pub fn new(
        capacity: usize,
        max_depth: [usize; N],
        heuristics: [fn(&State, &[Action]) -> isize; N],
    ) -> Self {
        Self {
            eval_caches: array::from_fn(|i| {
                Vec::from_iter(
                    std::iter::repeat_with(|| LruCache::new(NonZeroUsize::new(capacity).unwrap()))
                        .take(max_depth[i] + 1),
                )
            }),
            heuristics,
            move_cache: LruCache::new(NonZeroUsize::new(capacity).unwrap()),
            max_depth,
            greedys: heuristics.map(|h| GreedySolver::new(1, h)),
        }
    }

    pub fn eval(
        &mut self,
        root_path: &mut RootPath,
        mut state: State,
        depth: usize,
        // which heuristic we're on
        h: usize,
    ) -> Eval {
        // if we're at max depth, behave like greedy
        if depth == self.max_depth[h] {
            return self.greedys[h].eval(state, &mut self.move_cache);
        }
        // we already have this state cached for this depth and heuristic
        if let Some(eval) = self.eval_caches[h][depth].get(&state).copied() {
            // no more heuristics, use cached value
            if h + 1 == N {
                return eval;
            } else {
                // use next heuristic
                return self.eval(root_path, state, 0, h + 1);
            }
        }
        let horizon = root_path.len();
        while !state.is_win() {
            root_path.insert(state);
            state = apply_all_dominances(root_path, state, &mut self.move_cache);

            let mut max = (Eval::Loss, None);
            let actions = generate_moves(&state);
            for a in &actions {
                let new = state.apply_and_sort(*a);
                // we're repeating states
                if root_path.contains(&new) {
                    continue;
                }
                let eval = if depth < self.max_depth[h] {
                    self.eval(root_path, new, depth + 1, h)
                } else {
                    let new_actions = match self.move_cache.get(&new) {
                        Some(a) => a,
                        None => {
                            let actions = generate_moves(&new);
                            self.move_cache.put(new, actions);
                            self.move_cache.get(&new).unwrap()
                        }
                    };
                    Eval::H(self.heuristics[h](&new, new_actions))
                };
                if eval > max.0 {
                    max = (eval, Some(new));
                    // early terminate search
                    if eval == Eval::Win {
                        break;
                    }
                }
            }
            // check dead end or for a local min
            if max.1.is_none()
                || (h + 1 < N && max.0 < Eval::H(self.heuristics[h](&state, &actions)))
            {
                // check if we have a local minimum and another heuristic
                // the main difference from normal nested rollouts
                // || max.0 == Eval::Loss isn't in the paper from what I can tell,
                // but since I only return Loss on dead ends, I don't think
                // using the next heuristic would be a good idea
                let eval = if (h + 1 == N) || max.0 == Eval::Loss {
                    Eval::H(self.heuristics[h](&state, &actions))
                } else {
                    // remove state off the root path
                    root_path.pop();
                    self.eval(root_path, state, 0, h + 1)
                };
                // we ran out of unexplored moves
                root_path.rollback_with_cache(horizon, &mut self.eval_caches[h][depth], eval);
                return eval;
            }

            // already checked we had a new state earlier
            state = max.1.unwrap();
        }

        root_path.rollback_with_cache(horizon, &mut self.eval_caches[h][depth], Eval::Win);
        Eval::Win
    }
}

impl<const N: usize> Solver for MultistageNestedRolloutSolver<N> {
    fn next_move(
        &mut self,
        root_path: &mut RootPath,
        state: &State,
        actions: &[Action],
    ) -> Option<Action> {
        let mut max = (Eval::Loss, None);
        for a in actions {
            let new = state.apply_and_sort(*a);
            // already been to this state in our path
            if root_path.contains(&new) {
                continue;
            }
            let eval = self.eval(root_path, new, 0, 0);

            if eval > max.0 {
                max = (eval, Some(*a));
                // early break for wins
                if eval == Eval::Win {
                    break;
                }
            }
        }

        max.1
    }
}
