use crate::passed::{fence, idle, remaining, say};
use skein_lib::Rng;

#[test]
fn held_words_survive_mixed_runs_steps_and_fences() {
    for seed in 3922..3930 {
        let mut random = Rng::new(seed);
        let procedure = seed % 2 == 0;
        let mut world = idle(seed, procedure);
        let mut held = Vec::new();
        let mut next = 1;
        for _ in 0..3 {
            for _ in 0..=random.below(2) {
                say(&mut world, next, true);
                held.push(next);
                next += 1;
            }
            let ordinary = next;
            say(&mut world, ordinary, false);
            next += 1;
            if random.below(2) == 0 {
                say(&mut world, next, true);
                held.push(next);
                next += 1;
            }
            fence(&mut world, procedure, &[ordinary]);
            remaining(&world, &held);
        }
    }
}
