//! Exchange rates, from the free service Frankfurter, which collects them from
//! central banks and needs no key.

use super::{json_body, offline, Result, Source, Web};
use serde_json::Value;

const RATES: &str = "https://api.frankfurter.dev/v2/rates";

impl Web {
    /// `from` and `to` are codes such as "USD" and "EUR".
    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Result<Source> {
        let (from, to) = (code(from)?, code(to)?);
        let rates = if from == to {
            serde_json::json!([{ "date": "today", "rate": 1.0 }])
        } else {
            let request = self.agent.get(RATES).query("base", &from);
            let mut response = request.query("quotes", &to).call().map_err(offline)?;
            if !response.status().is_success() {
                return Err(format!("there is no exchange rate from {from} to {to}"));
            }
            json_body(&mut response)?
        };
        Ok(Source {
            title: format!("Exchange rate from {from} to {to}"),
            url: "https://frankfurter.dev/".into(),
            text: told(amount, &from, &to, &rates)
                .ok_or_else(|| format!("there is no exchange rate from {from} to {to}"))?,
            ..Default::default()
        })
    }
}

fn code(text: &str) -> Result<String> {
    let text = text.trim().to_uppercase();
    match text.len() == 3 && text.bytes().all(|b| b.is_ascii_uppercase()) {
        true => Ok(text),
        false => Err("a currency is given by its three letters, such as USD".into()),
    }
}

fn told(amount: f64, from: &str, to: &str, rates: &Value) -> Option<String> {
    let first = rates.as_array()?.first()?;
    let (rate, date) = (first["rate"].as_f64()?, first["date"].as_str()?);
    Some(format!(
        "{} {from} = {} {to}. The rate is {rate}, from {date}. A bank or a card charges a \
         little more.",
        round(amount),
        round(amount * rate)
    ))
}

/// Small amounts need more digits.
fn round(amount: f64) -> String {
    match amount.abs() {
        n if n >= 1.0 || n == 0.0 => format!("{amount:.2}"),
        _ => format!("{amount:.5}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_an_amount_with_its_rate() {
        let rates = serde_json::json!([{ "date": "2026-12-31", "base": "USD", "quote": "SAR", "rate": 3.75 }]);
        let text = told(250.0, "USD", "SAR", &rates).unwrap();
        assert!(text.starts_with("250.00 USD = 937.50 SAR. The rate is 3.75, from 2026-12-31."));
        assert!(told(1.0, "USD", "XXX", &serde_json::json!([])).is_none());
        assert!(code("dollars").is_err() && code(" usd ").unwrap() == "USD");
        assert_eq!(round(0.0021), "0.00210");
    }

    #[test]
    #[ignore = "asks the real service"]
    fn asks_for_a_rate() {
        let web = Web::new(Vec::new());
        println!("{}", web.convert(100.0, "usd", "egp").unwrap().text);
        assert!(web.convert(1.0, "USD", "QQQ").is_err());
    }
}
