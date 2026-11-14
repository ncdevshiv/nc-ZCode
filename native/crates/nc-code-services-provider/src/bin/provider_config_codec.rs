use std::io::Read;

use nc_code_services_provider::personal_config::canonicalize;
use serde_json::Value;

fn main() {
    let mut input = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("read stdin: {error}");
        std::process::exit(2);
    }
    let value: Value = match serde_json::from_str(&input) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("invalid JSON: {error}");
            std::process::exit(2);
        }
    };
    match canonicalize(&value) {
        Ok(canonical) => match serde_json::to_string(&canonical) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("serialize: {error}");
                std::process::exit(2);
            }
        },
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
