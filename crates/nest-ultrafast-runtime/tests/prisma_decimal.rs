//! Prisma's `Decimal` (decimal.js in `@prisma/client` 7.10.1) as `JSON.stringify` writes
//! it, checked against a real Node.js process on generated `numeric` texts: signs,
//! leading and trailing zeros, long fractions and integers around decimal.js's
//! exponent thresholds (`toExpNeg` -7, `toExpPos` 21), `NaN` and the infinities.
//!
//! Needs `node` on PATH and the repository's `node_modules` (`@prisma/client`).

use std::{
    io::Write,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::js::node::decimal_text;
use serde_json::{Value as Json, json};

fn node(script: &str, input: &Json) -> Json {
    let mut child = Command::new("node")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("run node");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "node failed");
    serde_json::from_slice(&output.stdout).expect("node prints JSON")
}

/// xorshift64*
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn digits(&mut self, n: u64) -> String {
        (0..n)
            .map(|_| char::from(b'0' + self.below(10) as u8))
            .collect()
    }
}

#[test]
fn decimals_print_as_decimal_js() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut inputs = vec![
        "0",
        "0.000",
        "12.50",
        "1e5",
        "NaN",
        "Infinity",
        "-Infinity",
        "0.0000001",
        "0.000001",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for _ in 0..3000 {
        let sign = if rng.below(3) == 0 { "-" } else { "" };
        let zeros = "0".repeat(rng.below(4) as usize);
        let int_len = rng.below(26);
        let int = rng.digits(int_len);
        let int = if int.is_empty() && rng.below(2) == 0 {
            "0".to_owned()
        } else {
            int
        };
        let frac_len = rng.below(32);
        let frac = format!(
            "{}{}{}",
            "0".repeat(rng.below(12) as usize),
            rng.digits(frac_len),
            "0".repeat(rng.below(4) as usize)
        );
        let text = if frac.is_empty() || rng.below(5) == 0 {
            format!("{sign}{zeros}{int}")
        } else {
            format!("{sign}{zeros}{int}.{frac}")
        };
        if !text.trim_start_matches('-').is_empty() {
            inputs.push(text);
        }
    }
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../node_modules/@prisma/client/runtime/client.js"
    );
    let script = format!(
        "const {{ Decimal }} = require({root:?});\
         let s = ''; process.stdin.on('data', (d) => (s += d)).on('end', () => \
         console.log(JSON.stringify(JSON.parse(s).map((x) => JSON.parse(JSON.stringify(new Decimal(x)))))));"
    );
    let expected = node(&script, &json!(inputs));
    let mut checked = 0;
    for (input, expected) in inputs.iter().zip(expected.as_array().unwrap()) {
        let expected = expected.as_str().unwrap();
        match decimal_text(input) {
            Some(actual) => {
                assert_eq!(actual, expected, "new Decimal({input:?})");
                checked += 1;
            }
            // A negative zero is refused (its `toJSON()` and `toString()` differ).
            None => assert_eq!(expected, "-0", "refused {input:?}"),
        }
    }
    assert!(checked > 2500, "{checked} checked");
}
