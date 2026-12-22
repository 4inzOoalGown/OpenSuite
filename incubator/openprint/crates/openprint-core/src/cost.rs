use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default)]
pub struct Rates {
    pub currency: String,
    pub price_g: Option<f64>,
    pub kwh_price: Option<f64>,
    pub avg_w: Option<f64>,
    pub wear_h: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Cost {
    pub currency: String,
    pub grams: Option<f64>,
    pub price_g: Option<f64>,
    pub hours: Option<f64>,
    pub avg_w: Option<f64>,
    pub kwh_price: Option<f64>,
    pub wear_h: Option<f64>,
    pub filament: Option<f64>,
    pub energy: Option<f64>,
    pub wear: Option<f64>,
    pub total: Option<f64>,
    pub complete: bool,
}

fn known(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite() && *x >= 0.0)
}

pub fn cost(r: &Rates, grams: Option<f64>, seconds: Option<f64>) -> Cost {
    let grams = known(grams);
    let hours = known(seconds).map(|s| s / 3600.0);
    let filament = known(grams.zip(r.price_g).map(|(g, p)| g * p));
    let energy = known(
        hours
            .zip(r.avg_w)
            .zip(r.kwh_price)
            .map(|((h, w), p)| h * w / 1000.0 * p),
    );
    let wear = known(hours.zip(r.wear_h).map(|(h, w)| h * w));
    let parts: Vec<f64> = [filament, energy, wear].into_iter().flatten().collect();
    Cost {
        currency: r.currency.clone(),
        grams,
        price_g: r.price_g,
        hours,
        avg_w: r.avg_w,
        kwh_price: r.kwh_price,
        wear_h: r.wear_h,
        filament,
        energy,
        wear,
        total: (!parts.is_empty()).then(|| parts.iter().sum()),
        complete: filament.is_some() && energy.is_some() && (r.wear_h.is_none() || wear.is_some()),
    }
}

pub fn supply(needed: Option<f64>, remaining: Option<f64>) -> Option<&'static str> {
    let (n, r) = known(needed).zip(known(remaining))?;
    Some(if r < n {
        "short"
    } else if r < n * 1.1 {
        "tight"
    } else {
        "ok"
    })
}
