//! Transação Bitcoin: varint, entradas, saídas, testemunha, txid e tamanho.
//!
//! É o formato que o PSBT v0 carrega (a transação não assinada, no formato
//! antigo, sem testemunha) e o que sai assinado para a rede.
//!
//! O `txid` é o SHA-256 duplo da serialização **sem** testemunhas; o texto
//! exibido é esse hash com os bytes invertidos, que é a convenção do Bitcoin.

use super::hash::sha256;

/// Teto defensivo para não alocar por causa de um varint absurdo num arquivo
/// corrompido.
const MAXIMO_ITENS: u64 = 100_000;

pub fn ler_varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let primeiro = *bytes.get(*pos)?;
    *pos += 1;
    let (valor, extra) = match primeiro {
        0xfd => (
            u16::from_le_bytes([*bytes.get(*pos)?, *bytes.get(*pos + 1)?]) as u64,
            2,
        ),
        0xfe => (
            u32::from_le_bytes([
                *bytes.get(*pos)?,
                *bytes.get(*pos + 1)?,
                *bytes.get(*pos + 2)?,
                *bytes.get(*pos + 3)?,
            ]) as u64,
            4,
        ),
        0xff => (
            u64::from_le_bytes([
                *bytes.get(*pos)?,
                *bytes.get(*pos + 1)?,
                *bytes.get(*pos + 2)?,
                *bytes.get(*pos + 3)?,
                *bytes.get(*pos + 4)?,
                *bytes.get(*pos + 5)?,
                *bytes.get(*pos + 6)?,
                *bytes.get(*pos + 7)?,
            ]),
            8,
        ),
        v => (v as u64, 0),
    };
    *pos += extra;
    Some(valor)
}

pub fn escrever_varint(valor: u64) -> Vec<u8> {
    match valor {
        0..=0xfc => vec![valor as u8],
        0xfd..=0xffff => {
            let mut saida = vec![0xfd];
            saida.extend_from_slice(&(valor as u16).to_le_bytes());
            saida
        }
        0x1_0000..=0xffff_ffff => {
            let mut saida = vec![0xfe];
            saida.extend_from_slice(&(valor as u32).to_le_bytes());
            saida
        }
        _ => {
            let mut saida = vec![0xff];
            saida.extend_from_slice(&valor.to_le_bytes());
            saida
        }
    }
}

fn ler_bytes<'a>(bytes: &'a [u8], pos: &mut usize, n: usize) -> Option<&'a [u8]> {
    let dados = bytes.get(*pos..*pos + n)?;
    *pos += n;
    Some(dados)
}

fn ler_vetor(bytes: &[u8], pos: &mut usize) -> Option<Vec<u8>> {
    let n = ler_varint(bytes, pos)?;
    if n > MAXIMO_ITENS * 100 {
        return None;
    }
    Some(ler_bytes(bytes, pos, n as usize)?.to_vec())
}

/* ---------------------------------------------------------------- tipos */

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutPoint {
    pub txid: [u8; 32],
    pub vout: u32,
}

impl OutPoint {
    fn ler(bytes: &[u8], pos: &mut usize) -> Option<OutPoint> {
        let mut txid = [0u8; 32];
        txid.copy_from_slice(ler_bytes(bytes, pos, 32)?);
        let vout = u32::from_le_bytes(ler_bytes(bytes, pos, 4)?.try_into().ok()?);
        Some(OutPoint { txid, vout })
    }

    pub fn serializar(&self) -> Vec<u8> {
        let mut saida = self.txid.to_vec();
        saida.extend_from_slice(&self.vout.to_le_bytes());
        saida
    }

    /// O `txid` na ordem em que aparece nos exploradores (bytes invertidos).
    pub fn txid_hex(&self) -> String {
        hex_invertido(&self.txid)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TxIn {
    pub anterior: OutPoint,
    pub script_sig: Vec<u8>,
    pub sequencia: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TxOut {
    pub valor: u64,
    pub script: Vec<u8>,
}

impl TxOut {
    pub fn serializar(&self) -> Vec<u8> {
        let mut saida = self.valor.to_le_bytes().to_vec();
        saida.extend(escrever_varint(self.script.len() as u64));
        saida.extend_from_slice(&self.script);
        saida
    }

    pub fn ler(bytes: &[u8], pos: &mut usize) -> Option<TxOut> {
        let valor = u64::from_le_bytes(ler_bytes(bytes, pos, 8)?.try_into().ok()?);
        let script = ler_vetor(bytes, pos)?;
        Some(TxOut { valor, script })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transacao {
    pub versao: i32,
    pub entradas: Vec<TxIn>,
    pub saidas: Vec<TxOut>,
    pub locktime: u32,
    /// Uma pilha por entrada; vazia quando não há testemunha.
    pub testemunhas: Vec<Vec<Vec<u8>>>,
}

impl Transacao {
    /// Lê uma transação em qualquer dos dois formatos (com ou sem testemunha).
    pub fn ler(bytes: &[u8]) -> Option<(Transacao, usize)> {
        let mut pos = 0usize;
        let versao = i32::from_le_bytes(ler_bytes(bytes, &mut pos, 4)?.try_into().ok()?);

        // Marcador 0x00 seguido de flag 0x01 é o formato witness.
        let tem_testemunha = bytes.get(pos) == Some(&0x00) && bytes.get(pos + 1) == Some(&0x01);
        if tem_testemunha {
            pos += 2;
        }

        let n_entradas = ler_varint(bytes, &mut pos)?;
        if n_entradas > MAXIMO_ITENS {
            return None;
        }
        let mut entradas = Vec::with_capacity(n_entradas as usize);
        for _ in 0..n_entradas {
            let anterior = OutPoint::ler(bytes, &mut pos)?;
            let script_sig = ler_vetor(bytes, &mut pos)?;
            let sequencia = u32::from_le_bytes(ler_bytes(bytes, &mut pos, 4)?.try_into().ok()?);
            entradas.push(TxIn {
                anterior,
                script_sig,
                sequencia,
            });
        }

        let n_saidas = ler_varint(bytes, &mut pos)?;
        if n_saidas > MAXIMO_ITENS {
            return None;
        }
        let mut saidas = Vec::with_capacity(n_saidas as usize);
        for _ in 0..n_saidas {
            saidas.push(TxOut::ler(bytes, &mut pos)?);
        }

        let mut testemunhas = Vec::new();
        if tem_testemunha {
            for _ in 0..n_entradas {
                let itens = ler_varint(bytes, &mut pos)?;
                if itens > MAXIMO_ITENS {
                    return None;
                }
                let mut pilha = Vec::with_capacity(itens as usize);
                for _ in 0..itens {
                    pilha.push(ler_vetor(bytes, &mut pos)?);
                }
                testemunhas.push(pilha);
            }
        }

        let locktime = u32::from_le_bytes(ler_bytes(bytes, &mut pos, 4)?.try_into().ok()?);
        Some((
            Transacao {
                versao,
                entradas,
                saidas,
                locktime,
                testemunhas,
            },
            pos,
        ))
    }

    fn escrever(&self, com_testemunha: bool) -> Vec<u8> {
        let mut saida = self.versao.to_le_bytes().to_vec();
        let testemunha = com_testemunha && self.testemunhas.iter().any(|p| !p.is_empty());
        if testemunha {
            saida.extend_from_slice(&[0x00, 0x01]);
        }
        saida.extend(escrever_varint(self.entradas.len() as u64));
        for entrada in &self.entradas {
            saida.extend(entrada.anterior.serializar());
            saida.extend(escrever_varint(entrada.script_sig.len() as u64));
            saida.extend_from_slice(&entrada.script_sig);
            saida.extend_from_slice(&entrada.sequencia.to_le_bytes());
        }
        saida.extend(escrever_varint(self.saidas.len() as u64));
        for saida_tx in &self.saidas {
            saida.extend(saida_tx.serializar());
        }
        if testemunha {
            for indice in 0..self.entradas.len() {
                let pilha = self.testemunhas.get(indice).cloned().unwrap_or_default();
                saida.extend(escrever_varint(pilha.len() as u64));
                for item in pilha {
                    saida.extend(escrever_varint(item.len() as u64));
                    saida.extend_from_slice(&item);
                }
            }
        }
        saida.extend_from_slice(&self.locktime.to_le_bytes());
        saida
    }

    pub fn serializar(&self) -> Vec<u8> {
        self.escrever(true)
    }

    pub fn serializar_sem_testemunha(&self) -> Vec<u8> {
        self.escrever(false)
    }

    fn hash_duplo(dados: &[u8]) -> [u8; 32] {
        sha256(&sha256(dados))
    }

    /// Hash interno (ordem de bytes natural); o texto é `txid_hex`.
    pub fn txid(&self) -> [u8; 32] {
        Self::hash_duplo(&self.serializar_sem_testemunha())
    }

    pub fn wtxid(&self) -> [u8; 32] {
        Self::hash_duplo(&self.serializar())
    }

    pub fn txid_hex(&self) -> String {
        hex_invertido(&self.txid())
    }

    pub fn peso(&self) -> usize {
        let base = self.serializar_sem_testemunha().len();
        let total = self.serializar().len();
        base * 3 + total
    }

    pub fn vsize(&self) -> usize {
        self.peso().div_ceil(4)
    }

    /// Transação final: scriptSig e testemunhas das entradas, como saem do
    /// PSBT finalizado.
    pub fn com_assinaturas(
        &self,
        script_sigs: &[Vec<u8>],
        testemunhas: &[Vec<Vec<u8>>],
    ) -> Option<Transacao> {
        if script_sigs.len() != self.entradas.len() || testemunhas.len() != self.entradas.len() {
            return None;
        }
        let mut nova = self.clone();
        for (i, entrada) in nova.entradas.iter_mut().enumerate() {
            entrada.script_sig = script_sigs[i].clone();
        }
        nova.testemunhas = testemunhas.to_vec();
        Some(nova)
    }
}

pub fn hex_invertido(bytes: &[u8; 32]) -> String {
    bytes.iter().rev().map(|b| format!("{b:02x}")).collect()
}

/* ------------------------------------------------------------- pushdata */

/// Empilha dados num script (OP_PUSHBYTES / OP_PUSHDATA1/2/4).
pub fn push_dados(dados: &[u8]) -> Vec<u8> {
    let mut saida = Vec::with_capacity(dados.len() + 5);
    match dados.len() {
        0..=75 => saida.push(dados.len() as u8),
        76..=0xff => {
            saida.push(0x4c);
            saida.push(dados.len() as u8);
        }
        0x100..=0xffff => {
            saida.push(0x4d);
            saida.extend_from_slice(&(dados.len() as u16).to_le_bytes());
        }
        _ => {
            saida.push(0x4e);
            saida.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        }
    }
    saida.extend_from_slice(dados);
    saida
}

/// Lê o item empilhado em `script` a partir de `pos`.
pub fn ler_push(script: &[u8], pos: &mut usize) -> Option<Vec<u8>> {
    let op = *script.get(*pos)?;
    *pos += 1;
    let tamanho = match op {
        0..=75 => op as usize,
        0x4c => {
            let n = *script.get(*pos)? as usize;
            *pos += 1;
            n
        }
        0x4d => {
            let n = u16::from_le_bytes([*script.get(*pos)?, *script.get(*pos + 1)?]) as usize;
            *pos += 2;
            n
        }
        0x4e => {
            let n = u32::from_le_bytes([
                *script.get(*pos)?,
                *script.get(*pos + 1)?,
                *script.get(*pos + 2)?,
                *script.get(*pos + 3)?,
            ]) as usize;
            *pos += 4;
            n
        }
        _ => return None,
    };
    let dados = script.get(*pos..*pos + tamanho)?.to_vec();
    *pos += tamanho;
    Some(dados)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn de_hex(texto: &str) -> Vec<u8> {
        let texto: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
        (0..texto.len() / 2)
            .map(|i| u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn varint_nas_fronteiras() {
        for valor in [
            0u64,
            1,
            0xfc,
            0xfd,
            0xffff,
            0x1_0000,
            0xffff_ffff,
            0x1_0000_0000,
        ] {
            let bytes = escrever_varint(valor);
            let mut pos = 0;
            assert_eq!(ler_varint(&bytes, &mut pos), Some(valor), "{valor}");
            assert_eq!(pos, bytes.len());
        }
        let mut pos = 0;
        assert_eq!(ler_varint(&[0xfd, 0x01], &mut pos), None);
    }

    #[test]
    fn le_a_transacao_do_bip143() {
        // Transação não assinada publicada no BIP143 (Native P2WPKH).
        let tx = de_hex(
            "0100000002fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f0000000000eeffffffef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a0100000000ffffffff02202cb206000000001976a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac9093510d000000001976a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac11000000",
        );
        let (transacao, consumido) = Transacao::ler(&tx).expect("transação");
        assert_eq!(consumido, tx.len());
        assert_eq!(transacao.entradas.len(), 2);
        assert_eq!(transacao.saidas.len(), 2);
        assert_eq!(transacao.saidas[0].valor, 112_340_000);
        assert_eq!(transacao.saidas[1].valor, 223_450_000);
        assert_eq!(transacao.locktime, 0x11);
        assert_eq!(transacao.entradas[0].sequencia, 0xffff_ffee);
        assert_eq!(transacao.serializar(), tx);
        assert!(transacao.testemunhas.is_empty());
        assert_eq!(transacao.peso(), tx.len() * 4);
    }

    #[test]
    fn le_e_escreve_com_testemunha() {
        // Transação assinada do BIP143 (Native P2WPKH), com witness.
        let tx = de_hex(
            "01000000000102fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f00000000494830450221008b9d1dc26ba6a9cb62127b02742fa9d754cd3bebf337f7a55d114c8e5cdd30be022040529b194ba3f9281a99f2b1c0a19c0489bc22ede944ccf4ecbab4cc618ef3ed01eeffffffef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a0100000000ffffffff02202cb206000000001976a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac9093510d000000001976a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac000247304402203609e17b84f6a7d30c80bfa610b5b4542f32a8a0d5447a12fb1366d7f01cc44a0220573a954c4518331561406f90300e8f3358f51928d43c212a8caed02de67eebee01 21025476c2e83188368da1ff3e292e7acafcdb3566bb0ad253f62fc70f07aeee635711000000",
        );
        let (transacao, consumido) = Transacao::ler(&tx).expect("transação");
        assert_eq!(consumido, tx.len());
        assert_eq!(transacao.testemunhas.len(), 2);
        assert_eq!(transacao.testemunhas[0].len(), 0);
        assert_eq!(transacao.testemunhas[1].len(), 2);
        assert_eq!(transacao.serializar(), tx);
        // txid ignora a testemunha; wtxid não.
        assert_ne!(transacao.txid(), transacao.wtxid());
        assert_eq!(transacao.txid_hex().len(), 64);
        // O peso tem de ser menor que 4× o tamanho antigo, senão não há witness.
        assert!(transacao.peso() < tx.len() * 4);
        assert_eq!(
            transacao.txid(),
            Transacao::hash_duplo(&transacao.serializar_sem_testemunha())
        );
    }

    #[test]
    fn push_dados_e_leitura() {
        for dados in [vec![], vec![0x01; 75], vec![0x02; 76], vec![0x03; 300]] {
            let script = push_dados(&dados);
            let mut pos = 0;
            assert_eq!(ler_push(&script, &mut pos), Some(dados.clone()));
            assert_eq!(pos, script.len());
        }
        let mut pos = 0;
        assert_eq!(ler_push(&[0x05, 0x01], &mut pos), None);
    }

    #[test]
    fn truncada_e_recusada() {
        let tx = de_hex("0100000002fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f0000000000eeffffff");
        assert!(Transacao::ler(&tx).is_none());
        assert!(Transacao::ler(&[]).is_none());
    }
}
