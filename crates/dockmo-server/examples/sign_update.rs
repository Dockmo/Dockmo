//! Test helper for web/e2e/update.mjs: signs a file with a throwaway key and
//! prints the public key. Real releases are signed with scripts/sign-release.mjs.

fn main() {
    let file = std::env::args().nth(1).expect("usage: sign_update <file>");
    let data = std::fs::read(&file).expect("read");
    let kp = minisign::KeyPair::generate_unencrypted_keypair().expect("key");
    let sig = minisign::sign(Some(&kp.pk), &kp.sk, &data[..], None, None).expect("sign");
    std::fs::write(format!("{file}.minisig"), sig.into_string()).expect("write");
    println!("{}", kp.pk.to_base64());
}
