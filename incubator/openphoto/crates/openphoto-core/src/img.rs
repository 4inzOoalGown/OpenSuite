use rayon::prelude::*;

pub const BAND: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub data: Vec<f32>,
}

impl Img {
    pub fn new(w: usize, h: usize) -> Img {
        Img {
            w,
            h,
            data: vec![0.0; w * h * 3],
        }
    }
    pub fn filled(w: usize, h: usize, rgb: [f32; 3]) -> Img {
        let mut i = Img::new(w, h);
        for p in i.data.as_chunks_mut::<3>().0.iter_mut() {
            p.copy_from_slice(&rgb);
        }
        i
    }
    pub fn from_fn(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Img {
        let mut i = Img::new(w, h);
        i.data
            .par_chunks_mut(w * 3)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..w {
                    row[x * 3..x * 3 + 3].copy_from_slice(&f(x, y));
                }
            });
        i
    }
    pub fn px(&self, x: usize, y: usize) -> [f32; 3] {
        let i = (y * self.w + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
    pub fn set(&mut self, x: usize, y: usize, v: [f32; 3]) {
        let i = (y * self.w + x) * 3;
        self.data[i..i + 3].copy_from_slice(&v);
    }
    pub fn mean(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> [f32; 3] {
        let mut s = [0f64; 3];
        let mut n = 0f64;
        for y in y0..y1.min(self.h) {
            for x in x0..x1.min(self.w) {
                let p = self.px(x, y);
                for c in 0..3 {
                    s[c] += p[c] as f64;
                }
                n += 1.0;
            }
        }
        let n = n.max(1.0);
        [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32]
    }
    pub fn map_px(&mut self, f: impl Fn(&mut [f32]) + Sync) {
        let w = self.w;
        self.data
            .par_chunks_mut(w * 3 * BAND)
            .for_each(|band| band.as_chunks_mut::<3>().0.iter_mut().for_each(|p| f(p)));
    }
    pub fn box_down(&self, factor: usize) -> Img {
        if factor <= 1 {
            return self.clone();
        }
        let w = (self.w / factor).max(1);
        let h = (self.h / factor).max(1);
        let fx = self.w as f32 / w as f32;
        let fy = self.h as f32 / h as f32;
        Img::from_fn(w, h, |x, y| {
            let x0 = (x as f32 * fx) as usize;
            let y0 = (y as f32 * fy) as usize;
            let x1 = (((x + 1) as f32 * fx) as usize).clamp(x0 + 1, self.w);
            let y1 = (((y + 1) as f32 * fy) as usize).clamp(y0 + 1, self.h);
            self.mean(x0, y0, x1, y1)
        })
    }
    pub fn fit_down(&self, max: usize) -> Img {
        let long = self.w.max(self.h);
        if long <= max {
            return self.clone();
        }
        let f = long.div_ceil(max);
        self.box_down(f)
    }
    pub fn sample(&self, x: f32, y: f32, c: usize) -> f32 {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let a = self.data[(y0 * self.w + x0) * 3 + c];
        let b = self.data[(y0 * self.w + x1) * 3 + c];
        let d = self.data[(y1 * self.w + x0) * 3 + c];
        let e = self.data[(y1 * self.w + x1) * 3 + c];
        if fx == 0.0 && fy == 0.0 {
            return a;
        }
        (a * (1.0 - fx) + b * fx) * (1.0 - fy) + (d * (1.0 - fx) + e * fx) * fy
    }
}

pub fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil().max(1.0) as i32;
    let mut k: Vec<f32> = (-r..=r)
        .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let s: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= s);
    k
}

pub fn blur_plane(p: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    if sigma <= 0.01 {
        return p.to_vec();
    }
    let k = gaussian_kernel(sigma);
    let r = (k.len() / 2) as isize;
    let mut tmp = vec![0f32; w * h];
    tmp.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let mut s = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let xx = (x as isize + j as isize - r).clamp(0, w as isize - 1) as usize;
                s += p[y * w + xx] * kv;
            }
            *out = s;
        }
    });
    let mut out = vec![0f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let mut s = 0.0;
            for (j, kv) in k.iter().enumerate() {
                let yy = (y as isize + j as isize - r).clamp(0, h as isize - 1) as usize;
                s += tmp[yy * w + x] * kv;
            }
            *o = s;
        }
    });
    out
}

pub fn threads() -> usize {
    rayon::current_num_threads()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_down_averages() {
        let i = Img::from_fn(4, 2, |x, _| [x as f32, 0.0, 1.0]);
        let d = i.box_down(2);
        assert_eq!((d.w, d.h), (2, 1));
        assert_eq!(d.px(0, 0), [0.5, 0.0, 1.0]);
        assert_eq!(d.px(1, 0), [2.5, 0.0, 1.0]);
    }

    #[test]
    fn blur_keeps_flat_planes() {
        let p = vec![0.25f32; 100];
        let b = blur_plane(&p, 10, 10, 2.0);
        assert!(b.iter().all(|v| (v - 0.25).abs() < 1e-6));
    }
}
