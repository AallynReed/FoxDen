//! The computer's own names, as its firmware reports them to Linux.

fn read(name: &str) -> Option<String> {
    let text = std::fs::read_to_string(format!("/sys/class/dmi/id/{name}")).ok()?;
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn board_name() -> Option<String> {
    read("board_name")
}

pub fn board_vendor() -> Option<String> {
    read("board_vendor")
}

pub fn product_name() -> Option<String> {
    read("product_name")
}
