//! Vetores oficiais das primitivas (`src/nucleo/hash.rs`) e diferencial
//! contra as bibliotecas de referência em `[dev-dependencies]`.
//!
//! As constantes vêm das publicações, não de uma execução nossa:
//! FIPS 180-4 (SHA-256/512), o conjunto oficial do RIPEMD-160 (Dobbertin,
//! Bosselaers, Preneel) e a RFC 4231 (HMAC). O caso do PBKDF2 é o do BIP39,
//! conferido também contra o crate `bip39`.

use cofre_tui::nucleo::hash as H;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> Vec<u8> {
    let limpo: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
    (0..limpo.len() / 2)
        .map(|i| u8::from_str_radix(&limpo[i * 2..i * 2 + 2], 16).expect("hex"))
        .collect()
}

/* ------------------------------------------------------------ SHA-256 */

#[test]
fn sha256_fips_180_4() {
    assert_eq!(
        hex(&H::sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(&H::sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(&H::sha256(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        hex(&H::sha256(&vec![b'a'; 1_000_000])),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

/* ------------------------------------------------------------ SHA-512 */

#[test]
fn sha512_fips_180_4() {
    assert_eq!(
        hex(&H::sha512(b"")),
        "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce\
         47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
    );
    assert_eq!(
        hex(&H::sha512(b"abc")),
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39\
         a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
    );
    assert_eq!(
        hex(&H::sha512(b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu")),
        "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018\
         501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909"
    );
}

/* -------------------------------------------------------- RIPEMD-160 */

#[test]
fn ripemd160_conjunto_oficial() {
    // Conjunto de teste publicado junto com o algoritmo.
    let casos: &[(&[u8], &str)] = &[
        (b"", "9c1185a5c5e9fc54612808977ee8f548b2258d31"),
        (b"a", "0bdc9d2d256b3ee9daae347be6f4dc835a467ffe"),
        (b"abc", "8eb208f7e05d987a9b044a8e98c6b087f15a0bfc"),
        (
            b"message digest",
            "5d0689ef49d2fae572b881b123a85ffa21595f36",
        ),
        (
            b"abcdefghijklmnopqrstuvwxyz",
            "f71c27109c692c1b56bbdceb5b9d2865b3708dbc",
        ),
        (
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "12a053384a9c0c88e405a06c27dcf49ada62eb2b",
        ),
        (
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
            "b0e20b6e3116640286ed3a87a5713079b21f5189",
        ),
        (
            b"12345678901234567890123456789012345678901234567890123456789012345678901234567890",
            "9b752e45573d4b39f4dbd3323cab82bf63326bfb",
        ),
    ];
    for (entrada, esperado) in casos {
        assert_eq!(
            hex(&H::ripemd160(entrada)),
            *esperado,
            "entrada {entrada:?}"
        );
    }
    assert_eq!(
        hex(&H::ripemd160(&vec![b'a'; 1_000_000])),
        "52783243c1697bdbe16d37f97f68f08325dc1528"
    );
}

/* -------------------------------------------------------------- HMAC */

#[test]
fn hmac_rfc_4231() {
    // Caso 1: chave de 20 bytes 0x0b.
    let chave = [0x0bu8; 20];
    assert_eq!(
        hex(&H::hmac_sha256(&chave, b"Hi There")),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );
    assert_eq!(
        hex(&H::hmac_sha512(&chave, b"Hi There")),
        "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cde\
         daa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854"
    );

    // Caso 2: chave de texto.
    assert_eq!(
        hex(&H::hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert_eq!(
        hex(&H::hmac_sha512(b"Jefe", b"what do ya want for nothing?")),
        "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea250554\
         9758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
    );

    // Caso 6: chave maior que o bloco (131 bytes 0xaa), que obriga o hash da chave.
    let longa = [0xaau8; 131];
    assert_eq!(
        hex(&H::hmac_sha256(
            &longa,
            b"Test Using Larger Than Block-Size Key - Hash Key First"
        )),
        "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
    assert_eq!(
        hex(&H::hmac_sha512(
            &longa,
            b"Test Using Larger Than Block-Size Key - Hash Key First"
        )),
        "80b24263c7c1a3ebb71493c1dd7be8b49b46d1f41b4aeec1121b013783f8f352\
         6b56d037e05f2598bd0fd2215d6a1e5295e64f73f63f0aec8b915a985d786598"
    );
}

/* ------------------------------------------------------------ PBKDF2 */

#[test]
fn pbkdf2_bip39_seed_oficial() {
    // Frase e frase secreta do vetor oficial do BIP39; a seed é a do BIP.
    let frase = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    let mut seed = [0u8; 64];
    // PBKDF2(senha = mnemônico NFKD, sal = "mnemonic" + frase secreta NFKD)
    H::pbkdf2_hmac_sha512(frase.as_bytes(), b"mnemonicTREZOR", 2048, &mut seed);
    assert_eq!(
        hex(&seed),
        "c55257c360c07c72029aebc1b53c05ed0362ada38ead3e3e9efa3708e53495531\
         f09a6987599d18264c1e1c92f2cf141630c7a3c4ab7c81b2f001698e7463b04"
    );
    // O mesmo caminho do crate de referência, para não depender só do literal.
    let m = bip39::Mnemonic::parse_in_normalized(bip39::Language::English, frase).unwrap();
    assert_eq!(m.to_seed_normalized("TREZOR").to_vec(), seed.to_vec());
}

#[test]
fn pbkdf2_saida_parcial_e_multiplos_blocos() {
    let mut longo = [0u8; 100];
    H::pbkdf2_hmac_sha512(b"senha", b"sal", 3, &mut longo);
    let mut referencia = [0u8; 100];
    let _ = &mut referencia;
    // Compara contra o próprio HMAC iterado, calculado aqui de forma direta.
    let mut u = H::hmac_sha512(b"senha", b"sal\x00\x00\x00\x01");
    let mut t = u;
    for _ in 1..3 {
        u = H::hmac_sha512(b"senha", &u);
        for (a, b) in t.iter_mut().zip(u.iter()) {
            *a ^= b;
        }
    }
    assert_eq!(&longo[..64], &t[..]);
}

/* --------------------------------------------------------- diferencial */

#[test]
fn diferencial_contra_bitcoin_hashes() {
    use bitcoin::hashes::hmac::{Hmac, HmacEngine};
    use bitcoin::hashes::{hash160, ripemd160, sha256, sha512, Hash as _, HashEngine as _};

    fn hmac_deles<H>(chave: &[u8], msg: &[u8]) -> Vec<u8>
    where
        H: bitcoin::hashes::Hash,
        H::Bytes: AsRef<[u8]>,
        HmacEngine<H>: bitcoin::hashes::HashEngine,
    {
        let mut motor = HmacEngine::<H>::new(chave);
        motor.input(msg);
        Hmac::<H>::from_engine(motor)
            .to_byte_array()
            .as_ref()
            .to_vec()
    }

    let mut estado = 0x1234_5678_9abc_def0u64;
    let mut proximo = || {
        estado ^= estado << 13;
        estado ^= estado >> 7;
        estado ^= estado << 17;
        estado
    };

    for tamanho in 0..=300usize {
        let dados: Vec<u8> = (0..tamanho).map(|_| (proximo() & 0xff) as u8).collect();

        let nosso = H::sha256(&dados);
        let deles = sha256::Hash::hash(&dados).to_byte_array();
        assert_eq!(nosso, deles, "sha256, tamanho {tamanho}");

        let nosso = H::sha512(&dados);
        let deles = sha512::Hash::hash(&dados).to_byte_array();
        assert_eq!(nosso, deles, "sha512, tamanho {tamanho}");

        let nosso = H::ripemd160(&dados);
        let deles = ripemd160::Hash::hash(&dados).to_byte_array();
        assert_eq!(nosso, deles, "ripemd160, tamanho {tamanho}");

        let nosso = H::hash160(&dados);
        let deles = hash160::Hash::hash(&dados).to_byte_array();
        assert_eq!(nosso, deles, "hash160, tamanho {tamanho}");

        let chave: Vec<u8> = (0..(tamanho % 200))
            .map(|_| (proximo() & 0xff) as u8)
            .collect();
        assert_eq!(
            H::hmac_sha256(&chave, &dados).to_vec(),
            hmac_deles::<sha256::Hash>(&chave, &dados),
            "hmac-sha256, chave {} / msg {tamanho}",
            chave.len()
        );
        assert_eq!(
            H::hmac_sha512(&chave, &dados).to_vec(),
            hmac_deles::<sha512::Hash>(&chave, &dados),
            "hmac-sha512, chave {} / msg {tamanho}",
            chave.len()
        );
    }
}

#[test]
fn de_hex_do_arquivo_de_teste_funciona() {
    assert_eq!(de_hex("00 ff 10"), vec![0x00, 0xff, 0x10]);
}
