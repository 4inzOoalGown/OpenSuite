use crate::question::Question;
use rand::seq::SliceRandom;
use rand::{rngs::StdRng, Rng, SeedableRng};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Pool {
    pub topic: i64,
    pub weight: f64,
    pub ids: Vec<i64>,
}

pub fn allocate(count: usize, pools: &[(i64, f64, usize)]) -> BTreeMap<i64, usize> {
    let mut alloc: BTreeMap<i64, usize> = pools.iter().map(|p| (p.0, 0)).collect();
    let mut remaining = count;
    loop {
        let active: Vec<&(i64, f64, usize)> = pools
            .iter()
            .filter(|p| p.1 > 0.0 && p.1.is_finite() && alloc[&p.0] < p.2)
            .collect();
        if remaining == 0 || active.is_empty() {
            break;
        }
        let total: f64 = active.iter().map(|p| p.1).sum();
        let mut shares: Vec<(i64, usize, f64, f64)> = active
            .iter()
            .map(|p| {
                let q = remaining as f64 * p.1 / total;
                (p.0, q.floor() as usize, q - q.floor(), p.1)
            })
            .collect();
        let mut left = remaining - shares.iter().map(|s| s.1).sum::<usize>();
        let mut order: Vec<usize> = (0..shares.len()).collect();
        order.sort_by(|&a, &b| {
            let (x, y) = (&shares[a], &shares[b]);
            y.2.partial_cmp(&x.2)
                .unwrap()
                .then(y.3.partial_cmp(&x.3).unwrap())
                .then(x.0.cmp(&y.0))
        });
        for i in order {
            if left == 0 {
                break;
            }
            shares[i].1 += 1;
            left -= 1;
        }
        for (topic, want, _, _) in shares {
            let cap = pools.iter().find(|p| p.0 == topic).unwrap().2;
            let a = alloc.get_mut(&topic).unwrap();
            let give = want.min(cap - *a);
            *a += give;
            remaining -= give;
        }
    }
    alloc
}

pub fn draw(count: usize, pools: &[Pool], seed: u64) -> Vec<i64> {
    let mut rng = StdRng::seed_from_u64(seed);
    let caps: Vec<(i64, f64, usize)> = pools
        .iter()
        .map(|p| (p.topic, p.weight, p.ids.len()))
        .collect();
    let alloc = allocate(count, &caps);
    let mut out = Vec::new();
    for p in pools {
        let mut ids = p.ids.clone();
        ids.shuffle(&mut rng);
        ids.truncate(alloc[&p.topic]);
        out.extend(ids);
    }
    out.shuffle(&mut rng);
    out
}

const CHOICE_STREAM: u64 = 0x6f72_6465_725f_6f66;

pub fn choice_rng(seed: u64) -> StdRng {
    StdRng::seed_from_u64(seed ^ CHOICE_STREAM)
}

pub fn choice_order(q: &Question, rng: &mut impl Rng) -> Option<Vec<usize>> {
    if q.keep_order {
        return None;
    }
    let mut order: Vec<usize> = (0..q.answer.choices()?.len()).collect();
    order.shuffle(rng);
    Some(order)
}

pub fn valid_order(order: &[usize], n: usize) -> bool {
    let mut seen = order.to_vec();
    seen.sort_unstable();
    seen.into_iter().eq(0..n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proportional_with_largest_remainder() {
        let a = allocate(25, &[(1, 1.0, 100), (2, 1.0, 100), (3, 2.0, 100)]);
        assert_eq!(a.values().sum::<usize>(), 25);
        assert_eq!((a[&1], a[&2], a[&3]), (6, 6, 13));
    }

    #[test]
    fn orders_are_permutations() {
        assert!(valid_order(&[2, 0, 1], 3));
        assert!(!valid_order(&[2, 0, 0], 3));
        assert!(!valid_order(&[0, 1], 3));
        assert!(!valid_order(&[1, 2, 3], 3));
    }
}
