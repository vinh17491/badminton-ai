//! Tạo gói tài khoản có sẵn cho app.
//! `cargo run --release -p badminton-core --example make_group -- test-accounts.local.json apps/app/src/group.json`
//! File vào (KHÔNG commit): {"password": "...", "members": [{"name": "...", "avatar": "🏸", "admin": true}]}

use badminton_core::group::{Member, Pack};

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(input), Some(output)) = (args.next(), args.next()) else {
        eprintln!("cách dùng: make_group <vào.local.json> <ra.json>");
        std::process::exit(2);
    };
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(input).unwrap()).unwrap();
    let password = v["password"].as_str().expect("thiếu password");
    let list = v["members"].as_array().expect("thiếu members");
    let members: Vec<Member> = list
        .iter()
        .map(|m| Member {
            name: m["name"].as_str().expect("thiếu name"),
            avatar: m["avatar"].as_str().unwrap_or("🏸"),
            banner: m["banner"].as_str().unwrap_or(""),
            password,
            admin: m["admin"].as_bool().unwrap_or(false),
        })
        .collect();
    // Gói cũ mở được bằng mật khẩu này thì chỉ thêm phần thiếu, để máy đang dùng không mất gì.
    let old: Option<Pack> = std::fs::read_to_string(&output).ok().and_then(|s| serde_json::from_str(&s).ok());
    let kept = old.as_ref().is_some_and(|p| members.iter().any(|m| p.login(m.name, password).is_some()));
    println!("{}", if kept { "Mở rộng gói cũ, giữ nguyên tài khoản" } else { "Tạo gói mới" });
    let pack = Pack::extend(old.as_ref(), &members, badminton_core::event::now_ms());
    std::fs::write(output, serde_json::to_string_pretty(&pack).unwrap()).unwrap();
    for m in &members {
        assert!(pack.login(m.name, password).is_some());
    }
    println!("Đã tạo {} tài khoản, {} admin", members.len(), members.iter().filter(|m| m.admin).count());
}
