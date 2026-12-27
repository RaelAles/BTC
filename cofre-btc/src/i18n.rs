//! Textos da interface em nove idiomas (`pt, en, es, fr, it, de, nl, ca, gl`),
//! com o mesmo contrato da skill ASCII UI: a lista de idiomas vai em ordem
//! alfabética pelo nome exibido, o automático resolve pelo locale do ambiente
//! e a escolha manual vale só para a sessão (nada é gravado).
//!
//! Os nomes das listas BIP39 são nomes próprios e não entram aqui.

/// Os nove idiomas de interface, em ordem alfabética pelo nome exibido:
/// català, deutsch, english, español, français, galego, italiano, nederlands,
/// português.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdiomaUi {
    Ca,
    De,
    En,
    Es,
    Fr,
    Gl,
    It,
    Nl,
    Pt,
}

pub const TODOS: [IdiomaUi; 9] = [
    IdiomaUi::Ca,
    IdiomaUi::De,
    IdiomaUi::En,
    IdiomaUi::Es,
    IdiomaUi::Fr,
    IdiomaUi::Gl,
    IdiomaUi::It,
    IdiomaUi::Nl,
    IdiomaUi::Pt,
];

impl IdiomaUi {
    /// Ordem da tabela de traduções (a mesma de `TODOS`).
    pub fn indice(self) -> usize {
        match self {
            IdiomaUi::Ca => 0,
            IdiomaUi::De => 1,
            IdiomaUi::En => 2,
            IdiomaUi::Es => 3,
            IdiomaUi::Fr => 4,
            IdiomaUi::Gl => 5,
            IdiomaUi::It => 6,
            IdiomaUi::Nl => 7,
            IdiomaUi::Pt => 8,
        }
    }

    /// Código de duas letras do botão do rodapé.
    pub fn codigo(self) -> &'static str {
        match self {
            IdiomaUi::Ca => "CA",
            IdiomaUi::De => "DE",
            IdiomaUi::En => "EN",
            IdiomaUi::Es => "ES",
            IdiomaUi::Fr => "FR",
            IdiomaUi::Gl => "GL",
            IdiomaUi::It => "IT",
            IdiomaUi::Nl => "NL",
            IdiomaUi::Pt => "PT",
        }
    }

    /// Nome do idioma no próprio idioma, como aparece na tela de idiomas.
    pub fn nome(self) -> &'static str {
        match self {
            IdiomaUi::Ca => "català",
            IdiomaUi::De => "deutsch",
            IdiomaUi::En => "english",
            IdiomaUi::Es => "español",
            IdiomaUi::Fr => "français",
            IdiomaUi::Gl => "galego",
            IdiomaUi::It => "italiano",
            IdiomaUi::Nl => "nederlands",
            IdiomaUi::Pt => "português",
        }
    }

    /// Idioma automático do ambiente: `LC_ALL`, depois `LC_MESSAGES`, depois
    /// `LANG`. O primeiro definido e não vazio manda; valor desconhecido ou
    /// `C` cai no português, que é o padrão do produto.
    pub fn do_ambiente() -> Self {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(valor) = std::env::var(var) {
                if valor.trim().is_empty() {
                    continue;
                }
                return Self::de_locale(&valor).unwrap_or(IdiomaUi::Pt);
            }
        }
        IdiomaUi::Pt
    }

    /// Resolve um locale POSIX (`pt_BR.UTF-8`, `en_US`, `fr`) sem consultar o
    /// ambiente. Separado de `do_ambiente` para o teste não depender de
    /// variáveis do processo.
    pub fn de_locale(valor: &str) -> Option<Self> {
        let base = valor.split(['.', '@']).next().unwrap_or("");
        let lingua = base.split(['_', '-']).next().unwrap_or("");
        match lingua.to_ascii_lowercase().as_str() {
            "ca" => Some(IdiomaUi::Ca),
            "de" => Some(IdiomaUi::De),
            "en" => Some(IdiomaUi::En),
            "es" => Some(IdiomaUi::Es),
            "fr" => Some(IdiomaUi::Fr),
            "gl" => Some(IdiomaUi::Gl),
            "it" => Some(IdiomaUi::It),
            "nl" => Some(IdiomaUi::Nl),
            "pt" => Some(IdiomaUi::Pt),
            _ => None,
        }
    }

    /// Texto da chave no idioma.
    pub fn t(self, chave: Chave) -> &'static str {
        let i = self.indice();
        match chave {
            Chave::Idioma => ["idioma", "sprache", "language", "idioma", "langue", "idioma", "lingua", "taal", "idioma"][i],
            Chave::Idiomas => ["idiomes", "sprachen", "languages", "idiomas", "langues", "idiomas", "lingue", "talen", "idiomas"][i],
            Chave::ListaBip39 => ["llista BIP39", "BIP39-liste", "BIP39 list", "lista BIP39", "liste BIP39", "lista BIP39", "lista BIP39", "BIP39-lijst", "lista BIP39"][i],
            Chave::Automatico => ["automàtic", "automatisch", "automatic", "automático", "automatique", "automático", "automatico", "automatisch", "automático"][i],
            Chave::Voltar => ["tornar", "zurück", "back", "volver", "retour", "volver", "indietro", "terug", "voltar"][i],
            Chave::Cancelar => ["cancel·lar", "abbrechen", "cancel", "cancelar", "annuler", "cancelar", "annulla", "annuleren", "cancelar"][i],
            Chave::Importar => ["importar", "importieren", "import", "importar", "importer", "importar", "importa", "importeren", "importar"][i],
            Chave::Criar => ["crear", "erstellen", "create", "crear", "créer", "crear", "crea", "aanmaken", "criar"][i],
            Chave::Assinar => ["signar", "signieren", "sign", "firmar", "signer", "asinar", "firma", "ondertekenen", "assinar"][i],
            Chave::Confirmar => ["confirmar", "bestätigen", "confirm", "confirmar", "confirmer", "confirmar", "conferma", "bevestigen", "confirmar"][i],
            Chave::Desfazer => ["desfer", "rückgängig", "undo", "deshacer", "défaire", "desfacer", "disfa", "ongedaan maken", "desfazer"][i],
            Chave::Mover => ["moure", "bewegen", "move", "mover", "déplacer", "mover", "muovi", "verplaatsen", "mover"][i],
            Chave::Sugestoes => ["suggeriments", "vorschläge", "suggestions", "sugerencias", "suggestions", "suxestións", "suggerimenti", "suggesties", "sugestões"][i],
            Chave::Palavras => ["paraules", "wörter", "words", "palabras", "mots", "palabras", "parole", "woorden", "palavras"][i],
            Chave::Registrar => ["registrar", "erfassen", "record", "registrar", "enregistrer", "rexistrar", "registra", "vastleggen", "registrar"][i],
            Chave::Cara => ["cara", "kopf", "heads", "cara", "face", "cara", "testa", "kop", "cara"][i],
            Chave::Coroa => ["creu", "zahl", "tails", "cruz", "pile", "cruz", "croce", "munt", "coroa"][i],
            Chave::Moeda => ["moneda", "münze", "coin", "moneda", "pièce", "moeda", "moneta", "munt", "moeda"][i],
            Chave::Dado => ["dau", "würfel", "die", "dado", "dé", "dado", "dado", "dobbelsteen", "dado"][i],
            Chave::Escolher => ["triar", "auswählen", "choose", "elegir", "choisir", "escoller", "scegli", "kiezen", "escolher"][i],
            Chave::Chave => ["clau", "schlüssel", "key", "clave", "clé", "chave", "chiave", "sleutel", "chave"][i],
            Chave::Qrcode => ["QRCode", "QRCode", "QRCode", "QRCode", "QRCode", "QRCode", "QRCode", "QRCode", "QRCode"][i],
            Chave::Sair => ["sortir", "beenden", "exit", "salir", "quitter", "saír", "esci", "afsluiten", "sair"][i],
            Chave::Gerar => ["generar", "erzeugen", "generate", "generar", "générer", "xerar", "genera", "genereren", "gerar"][i],
            Chave::Restaurar => ["restaurar", "wiederherstellen", "restore", "restaurar", "restaurer", "restaurar", "ripristina", "herstellen", "restaurar"][i],
            Chave::Sobre => ["quant a", "über", "about", "acerca de", "à propos", "acerca de", "informazioni", "over", "sobre"][i],
            Chave::Conta => ["compte", "konto", "account", "cuenta", "compte", "conta", "conto", "account", "conta"][i],
            Chave::Rolar => ["desplaça", "scrollen", "scroll", "desplazar", "défiler", "desprazar", "scorri", "scrollen", "rolar"][i],
            Chave::Tema => ["tema", "design", "theme", "tema", "thème", "tema", "tema", "thema", "tema"][i],
            Chave::Entropia => ["entropia", "entropie", "entropy", "entropía", "entropie", "entropía", "entropia", "entropie", "entropia"][i],
            Chave::Passphrase => ["passphrase", "passphrase", "passphrase", "passphrase", "passphrase", "passphrase", "passphrase", "passphrase", "passphrase"][i],
            Chave::CofreBtc => ["Cofre BTC", "Cofre BTC", "Cofre BTC", "Cofre BTC", "Cofre BTC", "Cofre BTC", "Cofre BTC", "Cofre BTC", "Cofre BTC"][i],
            Chave::Erro => ["error", "fehler", "error", "error", "erreur", "erro", "errore", "fout", "erro"][i],
            Chave::Vazio => ["buit", "leer", "empty", "vacío", "vide", "baleiro", "vuoto", "leeg", "vazio"][i],
            Chave::Ok => ["ok", "ok", "ok", "ok", "ok", "ok", "ok", "ok", "ok"][i],
            Chave::Atencao => ["atenció", "achtung", "warning", "atención", "attention", "atención", "attenzione", "let op", "atenção"][i],
            Chave::Lancamentos => ["llençaments", "würfe", "rolls", "lanzamientos", "lancers", "lanzamentos", "lanci", "worpen", "lançamentos"][i],
            Chave::Vazia => ["buida", "leer", "empty", "vacía", "vide", "baleira", "vuota", "leeg", "vazia"][i],
            Chave::VazioGeraSemPassphrase => ["buit genera sense passphrase", "leer erzeugt ohne passphrase", "empty generates without passphrase", "vacío genera sin passphrase", "vide génère sans passphrase", "baleiro xera sen passphrase", "vuoto genera senza passphrase", "leeg genereert zonder passphrase", "vazio gera sem passphrase"][i],
            Chave::TerminalPequeno => ["terminal petit: mínim {} d'amplada i {} d'alçada", "terminal zu klein: mindestens {} breit und {} hoch", "terminal too small: minimum {} wide and {} high", "terminal pequeño: mínimo {} de ancho y {} de alto", "terminal trop petit : minimum {} de large et {} de haut", "terminal pequeno: mínimo {} de ancho e {} de alto", "terminale troppo piccolo: minimo {} di larghezza e {} di altezza", "terminal te klein: minimaal {} breed en {} hoog", "terminal pequeno: mínimo {} de largura e {} de altura"][i],
            Chave::NenhumaChave => ["cap clau en aquesta sessió", "kein schlüssel in dieser sitzung", "no key in this session", "ninguna clave en esta sesión", "aucune clé dans cette session", "ningunha chave nesta sesión", "nessuna chiave in questa sessione", "geen sleutel in deze sessie", "nenhuma chave nesta sessão"][i],
            Chave::NenhumArquivo => ["cap fitxer en aquesta carpeta", "keine datei in diesem ordner", "no file in this folder", "ningún archivo en esta carpeta", "aucun fichier dans ce dossier", "ningún ficheiro nesta carpeta", "nessun file in questa cartella", "geen bestand in deze map", "nenhum arquivo nesta pasta"][i],
            Chave::GereImporteChave => ["genera o importa la clau abans d'obrir un PSBT", "erzeuge oder importiere den schlüssel, bevor du ein PSBT öffnest", "generate or import the key before opening a PSBT", "genera o importa la clave antes de abrir un PSBT", "générez ou importez la clé avant d'ouvrir un PSBT", "xera ou importa a chave antes de abrir un PSBT", "genera o importa la chiave prima di aprire un PSBT", "genereer of importeer de sleutel voordat je een PSBT opent", "gere ou importe a chave antes de abrir um PSBT"][i],
            Chave::CarteiraErro => ["genera o importa la clau abans d'obrir un PSBT.", "erzeuge oder importiere den schlüssel, bevor du ein PSBT öffnest.", "generate or import the key before opening a PSBT.", "genera o importa la clave antes de abrir un PSBT.", "générez ou importez la clé avant d'ouvrir un PSBT.", "xera ou importa a chave antes de abrir un PSBT.", "genera o importa la chiave prima di aprire un PSBT.", "genereer of importeer de sleutel voordat je een PSBT opent.", "gere ou importe a chave antes de abrir um PSBT."][i],
            Chave::ChavePublicaNaoCabe => ["la clau pública no cap al QR", "der öffentliche schlüssel passt nicht in den QR", "the public key does not fit in the QR", "la clave pública no cabe en el QR", "la clé publique ne tient pas dans le QR", "a chave pública non cabe no QR", "la chiave pubblica non entra nel QR", "de publieke sleutel past niet in de QR", "a chave pública não cabe no QR"][i],
            Chave::Faltam => ["falten {} {}", "es fehlen {} {}", "missing {} {}", "faltan {} {}", "il manque {} {}", "faltan {} {}", "mancano {} {}", "{} {} ontbreken", "faltam {} {}"][i],
            Chave::Coluna => ["columna", "spalte", "column", "columna", "colonne", "columna", "colonna", "kolom", "coluna"][i],
            Chave::Colunas => ["columnes", "spalten", "columns", "columnas", "colonnes", "columnas", "colonne", "kolommen", "colunas"][i],
            Chave::Linha => ["línia", "zeile", "row", "línea", "ligne", "liña", "riga", "regel", "linha"][i],
            Chave::Linhas => ["línies", "zeilen", "rows", "líneas", "lignes", "liñas", "righe", "regels", "linhas"][i],
            Chave::E => [" i ", " und ", " and ", " y ", " et ", " e ", " e ", " en ", " e "][i],
            Chave::TerminalPequenoQr => ["terminal petit per al QR; {}; amplia la finestra", "terminal zu klein für den QR; {}; vergrößere das fenster", "terminal too small for the QR; {}; enlarge the window", "terminal pequeño para el QR; {}; amplía la ventana", "terminal trop petit pour le QR ; {} ; agrandissez la fenêtre", "terminal pequeno para o QR; {}; amplía a xanela", "terminale troppo piccolo per il QR; {}; ingrandisci la finestra", "terminal te klein voor de QR; {}; vergroot het venster", "terminal pequeno para o QR; {}; aumente a janela"][i],
            Chave::As23NaoFecham => ["[ les 23 no tanquen en cap llista ]", "[ die 23 schließen in keiner liste ]", "[ the 23 do not close in a list ]", "[ las 23 no cierran en una lista ]", "[ les 23 ne ferment pas dans une liste ]", "[ as 23 non pechan nunha lista ]", "[ le 23 non chiudono in una lista ]", "[ de 23 sluiten niet in een lijst ]", "[ as 23 não fecham numa lista ]"][i],
            Chave::CompleteAs23 => ["[ completa les 23 primeres paraules ]", "[ vervollständige die ersten 23 wörter ]", "[ complete the first 23 words ]", "[ completa las 23 primeras palabras ]", "[ complétez les 23 premiers mots ]", "[ completa as 23 primeiras palabras ]", "[ completa le prime 23 parole ]", "[ vul de eerste 23 woorden aan ]", "[ complete as 23 primeiras palavras ]"][i],
            Chave::SemSugestoesValidas => ["[ sense suggeriments vàlids ]", "[ keine gültigen vorschläge ]", "[ no valid suggestions ]", "[ sin sugerencias válidas ]", "[ aucune suggestion valide ]", "[ sen suxestións válidas ]", "[ nessun suggerimento valido ]", "[ geen geldige suggesties ]", "[ sem sugestões válidas ]"][i],
            Chave::SemSugestoes => ["[ sense suggeriments ]", "[ keine vorschläge ]", "[ no suggestions ]", "[ sin sugerencias ]", "[ aucune suggestion ]", "[ sen suxestións ]", "[ nessun suggerimento ]", "[ geen suggesties ]", "[ sem sugestões ]"][i],
            Chave::MaisSugestoes => ["[ +{} suggeriments ]", "[ +{} vorschläge ]", "[ +{} suggestions ]", "[ +{} sugerencias ]", "[ +{} suggestions ]", "[ +{} suxestións ]", "[ +{} suggerimenti ]", "[ +{} suggesties ]", "[ +{} sugestões ]"][i],
            Chave::ContadorImportacao => ["[ {} de {} paraules ]", "[ {} von {} wörtern ]", "[ {} of {} words ]", "[ {} de {} palabras ]", "[ {} sur {} mots ]", "[ {} de {} palabras ]", "[ {} di {} parole ]", "[ {} van {} woorden ]", "[ {} de {} palavras ]"][i],
            Chave::SobreP1 => ["Signador Bitcoin fora de línia en terminal, Cofre BTC genera una frase BIP39 de 24 paraules a partir de 256 bits d'entropia (del CSPRNG del sistema, d'una moneda o d'un dau) o importa una frase existent, i en deriva els quatre comptes del Monitor, amb els mateixos camins i les mateixes adreces.", "Ein Offline-Bitcoin-Signierer im Terminal: Cofre BTC erzeugt eine BIP39-Phrase aus 24 Wörtern aus 256 Bit Entropie (vom CSPRNG des Systems, von einer Münze oder einem Würfel) oder importiert eine vorhandene Phrase und leitet daraus die vier Monitor-Konten mit denselben Pfaden und denselben Adressen ab.", "A terminal offline Bitcoin signer, Cofre BTC generates a 24-word BIP39 phrase from 256 bits of entropy (from the system CSPRNG, a coin or a die) or imports an existing phrase, and derives from it the four Monitor accounts, with the same paths and the same addresses.", "Firmador offline de Bitcoin en terminal, Cofre BTC genera una frase BIP39 de 24 palabras a partir de 256 bits de entropía (del CSPRNG del sistema, de una moneda o de un dado) o importa una frase existente, y deriva de ella las cuatro cuentas del Monitor, con los mismos caminos y las mismas direcciones.", "Signataire Bitcoin hors ligne en terminal, Cofre BTC génère une phrase BIP39 de 24 mots à partir de 256 bits d'entropie (du CSPRNG du système, d'une pièce ou d'un dé) ou importe une phrase existante, et en dérive les quatre comptes du Monitor, avec les mêmes chemins et les mêmes adresses.", "Asinador Bitcoin sen liña en terminal, Cofre BTC xera unha frase BIP39 de 24 palabras a partir de 256 bits de entropía (do CSPRNG do sistema, dunha moeda ou dun dado) ou importa unha frase existente, e deriva dela as catro contas do Monitor, cos mesmos camiños e os mesmos enderezos.", "Firmatario Bitcoin offline in terminale, Cofre BTC genera una frase BIP39 di 24 parole da 256 bit di entropia (dal CSPRNG del sistema, da una moneta o da un dado) o importa una frase esistente, e ne deriva i quattro conti del Monitor, con gli stessi percorsi e gli stessi indirizzi.", "Een offline Bitcoin-ondertekenaar in de terminal: Cofre BTC genereert een BIP39-frase van 24 woorden uit 256 bits entropie (van de CSPRNG van het systeem, van een munt of een dobbelsteen) of importeert een bestaande frase, en leidt daaruit de vier Monitor-accounts af, met dezelfde paden en dezelfde adressen.", "Assinador offline de Bitcoin em terminal, o Cofre BTC gera uma frase BIP39 de 24 palavras a partir de 256 bits de entropia (do CSPRNG do sistema, de uma moeda ou de um dado) ou importa uma frase existente, e deriva dela as quatro contas do Monitor, com os mesmos caminhos e os mesmos endereços."][i],
            Chave::SobreP2 => ["Llegeix un PSBT v0 muntat pel Monitor, mostra la destinació, el canvi i la comissió abans de signar amb ECDSA (RFC 6979) o Schnorr (BIP 340), i desa el signat al costat de l'original.", "Liest ein vom Monitor erstelltes PSBT v0, zeigt Ziel, Wechselgeld und Gebühr vor dem Signieren mit ECDSA (RFC 6979) oder Schnorr (BIP 340) und speichert das signierte neben dem Original.", "Reads a PSBT v0 built by Monitor, shows the destination, change and fee before signing with ECDSA (RFC 6979) or Schnorr (BIP 340), and writes the signed file next to the original.", "Lee un PSBT v0 montado por el Monitor, muestra el destino, el cambio y la comisión antes de firmar con ECDSA (RFC 6979) o Schnorr (BIP 340), y guarda el firmado junto al original.", "Lit un PSBT v0 construit par le Monitor, affiche la destination, le change et les frais avant de signer avec ECDSA (RFC 6979) ou Schnorr (BIP 340), et enregistre le signé à côté de l'original.", "Le un PSBT v0 montado polo Monitor, mostra o destino, o troco e a taxa antes de asinar con ECDSA (RFC 6979) ou Schnorr (BIP 340), e garda o asinado xunto ao orixinal.", "Legge un PSBT v0 costruito dal Monitor, mostra destinazione, resto e commissione prima di firmare con ECDSA (RFC 6979) o Schnorr (BIP 340), e salva il firmato accanto all'originale.", "Leest een door Monitor gemaakte PSBT v0, toont bestemming, wisselgeld en vergoeding voordat er wordt ondertekend met ECDSA (RFC 6979) of Schnorr (BIP 340), en schrijft het ondertekende bestand naast het origineel.", "Lê um PSBT v0 montado pelo Monitor, mostra o destino, o troco e a taxa antes de assinar com ECDSA (RFC 6979) ou Schnorr (BIP 340), e grava o assinado ao lado do original."][i],
            Chave::SobreP3 => ["Funciona fora de línia, sense servidor, sense xarxa i sense dependències externes. La frase i la passphrase queden només a la memòria d'aquesta sessió: no es desa res al disc. El terminal, però, guarda a l'scrollback tot el que s'ha dibuixat — inclosa la frase, la passphrase i les claus privades; neteja la pantalla en acabar.", "Funktioniert offline, ohne Server, Netzwerk oder externe Abhängigkeiten. Die Phrase und die Passphrase liegen nur im Speicher dieser Sitzung: nichts wird auf die Festplatte geschrieben. Das Terminal speichert jedoch im Scrollback alles, was gezeichnet wurde — einschließlich Phrase, Passphrase und privaten Schlüsseln; leere den Bildschirm am Ende.", "Works offline, without a server, network or external dependencies. The phrase and passphrase live only in this session's memory: nothing is written to disk. The terminal, however, keeps everything that was drawn in its scrollback — including the phrase, passphrase and private keys; clear the screen when you finish.", "Funciona sin conexión, sin servidor, sin red y sin dependencias externas. La frase y la passphrase quedan solo en la memoria de esta sesión: nada se guarda en disco. El terminal, sin embargo, guarda en el scrollback todo lo que se dibujó — incluida la frase, la passphrase y las claves privadas; limpia la pantalla al terminar.", "Fonctionne hors ligne, sans serveur, sans réseau et sans dépendances externes. La phrase et la passphrase restent uniquement dans la mémoire de cette session : rien n'est écrit sur le disque. Le terminal, en revanche, conserve dans son scrollback tout ce qui a été dessiné — y compris la phrase, la passphrase et les clés privées ; nettoyez l'écran à la fin.", "Funciona sen liña, sen servidor, sen rede e sen dependencias externas. A frase e a passphrase quedan só na memoria desta sesión: nada se grava no disco. O terminal, porén, garda no scrollback todo o que se debuxou — incluída a frase, a passphrase e as chaves privadas; limpa a pantalla ao rematar.", "Funziona offline, senza server, rete o dipendenze esterne. La frase e la passphrase restano solo nella memoria di questa sessione: nulla viene scritto su disco. Il terminale, però, conserva nello scrollback tutto ciò che è stato disegnato — compresa la frase, la passphrase e le chiavi private; pulisci lo schermo al termine.", "Werkt offline, zonder server, netwerk of externe afhankelijkheden. De frase en passphrase staan alleen in het geheugen van deze sessie: er wordt niets naar schijf geschreven. De terminal bewaart echter in de scrollback alles wat is getekend — inclusief de frase, de passphrase en de privésleutels; wis het scherm als je klaar bent.", "Funciona offline, sem servidor, sem rede e sem dependências externas. A frase e a passphrase ficam só na memória desta sessão: nada é gravado em disco. O terminal, porém, guarda no scrollback tudo o que foi desenhado — inclusive a frase, a passphrase e as chaves privadas; limpe a tela ao terminar."][i],
            Chave::SairP1 => ["Aquesta eina no desa res: la frase de 24 paraules, la passphrase, l'entropia i les claus derivades viuen només a la memòria d'aquesta sessió, i el mateix val per al PSBT en revisió.", "Dieses Werkzeug speichert nichts: die 24-Wörter-Phrase, die Passphrase, die Entropie und die abgeleiteten Schlüssel leben nur im Speicher dieser Sitzung, und dasselbe gilt für das PSBT in der Prüfung.", "This tool stores nothing: the 24-word phrase, the passphrase, the entropy and the derived keys live only in this session's memory, and the same goes for the PSBT under review.", "Esta herramienta no guarda nada: la frase de 24 palabras, la passphrase, la entropía y las claves derivadas viven solo en la memoria de esta sesión, y lo mismo vale para el PSBT en revisión.", "Cet outil ne conserve rien : la phrase de 24 mots, la passphrase, l'entropie et les clés dérivées vivent uniquement dans la mémoire de cette session, et il en va de même pour le PSBT en cours de révision.", "Esta ferramenta non garda nada: a frase de 24 palabras, a passphrase, a entropía e as chaves derivadas viven só na memoria desta sesión, e o mesmo vale para o PSBT en revisión.", "Questo strumento non salva nulla: la frase di 24 parole, la passphrase, l'entropia e le chiavi derivate vivono solo nella memoria di questa sessione, e lo stesso vale per il PSBT in revisione.", "Deze tool bewaart niets: de frase van 24 woorden, de passphrase, de entropie en de afgeleide sleutels staan alleen in het geheugen van deze sessie, en hetzelfde geldt voor de PSBT in beoordeling.", "Esta ferramenta não guarda nada: a frase de 24 palavras, a passphrase, a entropia e as chaves derivadas vivem só na memória desta sessão, e o mesmo vale para o PSBT em revisão."][i],
            Chave::SairP2 => ["Sortir esborra tot de la memòria. En tancar el programa, la frase, les claus, els camins i l'historial de la sessió deixen d'existir: no hi ha fitxer de cartera, base de dades ni memòria cau. El terminal, però, guarda a l'scrollback el que s'ha dibuixat, inclosa la frase, la passphrase i les claus privades; neteja la pantalla en acabar.", "Beenden löscht alles aus dem Speicher. Beim Schließen des Programms verschwinden Phrase, Schlüssel, Pfade und Sitzungsverlauf: keine Wallet-Datei, Datenbank oder Cache. Das Terminal bewahrt jedoch im Scrollback, was gezeichnet wurde, einschließlich Phrase, Passphrase und privaten Schlüsseln; leere den Bildschirm am Ende.", "Exit erases everything from memory. When the program closes, the phrase, keys, paths and session history cease to exist: there is no wallet file, database or cache. The terminal, however, keeps what was drawn in its scrollback, including the phrase, passphrase and private keys; clear the screen when you finish.", "Salir borra todo de la memoria. Al cerrar el programa, la frase, las claves, los caminos y el historial de la sesión dejan de existir: no hay archivo de cartera, base de datos ni caché. El terminal, sin embargo, guarda en el scrollback lo que se dibujó, incluida la frase, la passphrase y las claves privadas; limpia la pantalla al terminar.", "Quitter efface tout de la mémoire. À la fermeture du programme, la phrase, les clés, les chemins et l'historique de la session cessent d'exister : pas de fichier de portefeuille, de base de données ni de cache. Le terminal, en revanche, conserve dans son scrollback ce qui a été dessiné, y compris la phrase, la passphrase et les clés privées ; nettoyez l'écran à la fin.", "Saír borra todo da memoria. Ao pechar o programa, a frase, as chaves, os camiños e o historial da sesión deixan de existir: non hai ficheiro de carteira, base de datos nin caché. O terminal, porén, garda no scrollback o que se debuxou, incluída a frase, a passphrase e as chaves privadas; limpa a pantalla ao rematar.", "Esci cancella tutto dalla memoria. Alla chiusura del programma, la frase, le chiavi, i percorsi e lo storico della sessione smettono di esistere: nessun file di portafoglio, database o cache. Il terminale, però, conserva nello scrollback ciò che è stato disegnato, compresa la frase, la passphrase e le chiavi private; pulisci lo schermo al termine.", "Afsluiten wist alles uit het geheugen. Bij het sluiten van het programma verdwijnen de frase, sleutels, paden en sessiegeschiedenis: er is geen walletbestand, database of cache. De terminal bewaart echter in de scrollback wat is getekend, inclusief de frase, de passphrase en de privésleutels; wis het scherm als je klaar bent.", "Sair apaga tudo da memória. Ao fechar o programa, a frase, as chaves, os caminhos e o histórico da sessão deixam de existir: não há arquivo de carteira, banco de dados nem cache. O terminal, porém, guarda no scrollback o que foi desenhado, inclusive a frase, a passphrase e as chaves privadas; limpe a tela ao terminar."][i],
            Chave::SairP3 => ["L'únic fitxer que surt d'aquí és el PSBT signat, desat a la carpeta de l'original amb el prefix assinado- i només quan ho demanes.", "Die einzige Datei, die hier herausgeht, ist das signierte PSBT, gespeichert im Ordner des Originals mit dem Präfix assinado- und nur wenn du es verlangst.", "The only file that leaves here is the signed PSBT, written in the original's folder with the prefix assinado- and only when you ask.", "El único archivo que sale de aquí es el PSBT firmado, guardado en la carpeta del original con el prefijo assinado- y solo cuando lo pides.", "Le seul fichier qui sort d'ici est le PSBT signé, enregistré dans le dossier de l'original avec le préfixe assinado- et uniquement quand vous le demandez.", "O único ficheiro que sae de aquí é o PSBT asinado, gardado na carpeta do orixinal co prefixo assinado- e só cando o pides.", "L'unico file che esce da qui è il PSBT firmato, salvato nella cartella dell'originale con il prefisso assinado- e solo quando lo chiedi.", "Het enige bestand dat hier weggaat is de ondertekende PSBT, opgeslagen in de map van het origineel met het voorvoegsel assinado- en alleen wanneer je erom vraagt.", "O único arquivo que sai daqui é o PSBT assinado, gravado na pasta do original com o prefixo assinado- e só quando você pede."][i],
            Chave::Mnemonic => ["mnemonic", "mnemonic", "mnemonic", "mnemonic", "mnemonic", "mnemonic", "mnemonic", "mnemonic", "mnemonic"][i],
            Chave::Privadas => ["privades", "private", "private", "privadas", "privées", "privadas", "private", "privé", "privadas"][i],
            Chave::Publicas => ["públiques", "öffentliche", "public", "públicas", "publiques", "públicas", "pubbliche", "openbaar", "públicas"][i],
            Chave::Arquivo => ["fitxer", "datei", "file", "archivo", "fichier", "ficheiro", "file", "bestand", "arquivo"][i],
            Chave::Caminho => ["camí", "pfad", "path", "ruta", "chemin", "camiño", "percorso", "pad", "caminho"][i],
            Chave::Txid => ["txid", "txid", "txid", "txid", "txid", "txid", "txid", "txid", "txid"][i],
            Chave::Sequencia => ["seqüència", "sequenz", "sequence", "secuencia", "séquence", "secuencia", "sequenza", "reeks", "sequência"][i],
            Chave::Locktime => ["locktime", "locktime", "locktime", "locktime", "locktime", "locktime", "locktime", "locktime", "locktime"][i],
            Chave::Entrada => ["entrada", "eingang", "input", "entrada", "entrée", "entrada", "ingresso", "invoer", "entrada"][i],
            Chave::Troco => ["canvi", "wechselgeld", "change", "cambio", "change", "troco", "resto", "wisselgeld", "troco"][i],
            Chave::Saida => ["sortida", "ausgang", "output", "salida", "sortie", "saída", "uscita", "uitvoer", "saída"][i],
            Chave::Taxa => ["comissió", "gebühr", "fee", "comisión", "frais", "taxa", "commissione", "vergoeding", "taxa"][i],
            Chave::Externo => ["extern", "extern", "external", "externo", "externe", "externo", "esterno", "extern", "externo"][i],
            Chave::Rbf => ["rbf", "rbf", "rbf", "rbf", "rbf", "rbf", "rbf", "rbf", "rbf"][i],
            Chave::PsbtAssinado => ["PSBT signat; fitxer desat.", "PSBT signiert; datei gespeichert.", "PSBT signed; file written.", "PSBT firmado; archivo guardado.", "PSBT signé ; fichier enregistré.", "PSBT asinado; ficheiro gardado.", "PSBT firmato; file salvato.", "PSBT ondertekend; bestand opgeslagen.", "PSBT assinado; arquivo gravado."][i],
            Chave::PsbtJaTemAssinatura => ["aquest PSBT ja té signatura; només es pot mostrar.", "dieses PSBT hat bereits eine signatur; es kann nur angezeigt werden.", "this PSBT already has a signature; it can only be displayed.", "este PSBT ya tiene firma; solo se puede mostrar.", "ce PSBT a déjà une signature ; il ne peut qu'être affiché.", "este PSBT xa ten sinatura; só se pode mostrar.", "questo PSBT ha già una firma; può solo essere mostrato.", "deze PSBT heeft al een handtekening; hij kan alleen worden weergegeven.", "este PSBT já tem assinatura; ele só pode ser exibido."][i],
            Chave::Pressione9Confirmar => ["prem 9, Enter o clica a confirma; Esc cancel·la.", "drücke 9, Enter oder klicke auf bestätigen; Esc bricht ab.", "press 9, Enter or click confirm; Esc cancels.", "pulsa 9, Enter o haz clic en confirmar; Esc cancela.", "appuyez sur 9, Entrée ou cliquez sur confirmer ; Échap annule.", "preme 9, Enter ou clica en confirmar; Esc cancela.", "premi 9, Invio o fai clic su conferma; Esc annulla.", "druk op 9, Enter of klik op bevestigen; Esc annuleert.", "pressione 9, Enter ou clique em confirmar; Esc cancela."][i],
            Chave::RoleAteOFim => ["desplaça't fins al final per revisar les destinacions i la comissió abans de signar.", "scrolle bis zum Ende, um Ziele und Gebühr vor dem Signieren zu prüfen.", "scroll to the end to review the destinations and the fee before signing.", "desplázate hasta el final para revisar los destinos y la comisión antes de firmar.", "faites défiler jusqu'en bas pour vérifier les destinations et les frais avant de signer.", "despraz até o final para revisar os destinos e a taxa antes de asinar.", "scorri fino in fondo per rivedere le destinazioni e la commissione prima di firmare.", "scrol tot het einde om de bestemmingen en de kosten te controleren voordat je ondertekent.", "role até o fim para revisar os destinos e a taxa antes de assinar."][i],
            Chave::CaractereInvisivelIgnorado => ["caràcter invisible ignorat; comprova la passphrase.", "unsichtbares zeichen ignoriert; prüfe die passphrase.", "invisible character ignored; check the passphrase.", "carácter invisible ignorado; revisa la passphrase.", "caractère invisible ignoré ; vérifiez la passphrase.", "carácter invisible ignorado; comproba a passphrase.", "carattere invisibile ignorato; controlla la passphrase.", "onzichtbaar teken genegeerd; controleer de passphrase.", "caractere invisível ignorado; confira a passphrase."][i],
            Chave::Acima500 => ["per sobre de 500 sat/vB", "über 500 sat/vB", "above 500 sat/vB", "por encima de 500 sat/vB", "au-dessus de 500 sat/vB", "por riba de 500 sat/vB", "oltre 500 sat/vB", "boven 500 sat/vB", "acima de 500 sat/vB"][i],
            Chave::NenhumPsbtRevisao => ["cap PSBT en revisió.", "kein PSBT in prüfung.", "no PSBT under review.", "ningún PSBT en revisión.", "aucun PSBT en révision.", "ningún PSBT en revisión.", "nessun PSBT in revisione.", "geen PSBT in beoordeling.", "nenhum PSBT em revisão."][i],
            Chave::PsbtJaAssinadoSessao => ["aquest PSBT ja s'ha signat en aquesta sessió.", "dieses PSBT wurde in dieser sitzung bereits signiert.", "this PSBT has already been signed in this session.", "este PSBT ya se ha firmado en esta sesión.", "ce PSBT a déjà été signé dans cette session.", "este PSBT xa foi asinado nesta sesión.", "questo PSBT è già stato firmato in questa sessione.", "deze PSBT is in deze sessie al ondertekend.", "este PSBT já foi assinado nesta sessão."][i],
            Chave::ArquivoJaExiste => ["{} ja existeix; mou el fitxer per no esborrar la signatura anterior.", "{} existiert bereits; verschiebe die datei, damit die vorherige signatur nicht gelöscht wird.", "{} already exists; move the file so the previous signature is not overwritten.", "{} ya existe; mueve el archivo para no borrar la firma anterior.", "{} existe déjà ; déplacez le fichier pour ne pas effacer la signature précédente.", "{} xa existe; move o ficheiro para non borrar a sinatura anterior.", "{} esiste già; sposta il file per non cancellare la firma precedente.", "{} bestaat al; verplaats het bestand om de vorige handtekening niet te wissen.", "{} já existe; mova o arquivo para não apagar a assinatura anterior."][i],
            Chave::NaoFoiPossivelGravar => ["no s'ha pogut desar {}: {}", "konnte {} nicht speichern: {}", "could not write {}: {}", "no se pudo guardar {}: {}", "impossible d'enregistrer {} : {}", "non foi posible gravar {}: {}", "impossibile salvare {}: {}", "kon {} niet opslaan: {}", "não foi possível gravar {}: {}"][i],
            Chave::NaoFoiPossivelLerArquivo => ["no s'ha pogut llegir el fitxer: {}", "datei konnte nicht gelesen werden: {}", "could not read the file: {}", "no se pudo leer el archivo: {}", "impossible de lire le fichier : {}", "non foi posible ler o ficheiro: {}", "impossibile leggere il file: {}", "kon het bestand niet lezen: {}", "não foi possível ler o arquivo: {}"][i],
            Chave::ArquivoGrandeDemais => ["fitxer massa gran; tria un PSBT de fins a 4 MiB.", "datei zu groß; wähle ein PSBT bis 4 MiB.", "file too large; choose a PSBT up to 4 MiB.", "archivo demasiado grande; elige un PSBT de hasta 4 MiB.", "fichier trop volumineux ; choisissez un PSBT jusqu'à 4 Mio.", "ficheiro demasiado grande; escolle un PSBT de ata 4 MiB.", "file troppo grande; scegli un PSBT fino a 4 MiB.", "bestand te groot; kies een PSBT van maximaal 4 MiB.", "arquivo grande demais; escolha um PSBT de até 4 MiB."][i],
            Chave::NaoFoiPossivelLerPasta => ["no s'ha pogut llegir la carpeta: {}", "ordner konnte nicht gelesen werden: {}", "could not read the folder: {}", "no se pudo leer la carpeta: {}", "impossible de lire le dossier : {}", "non foi posible ler a carpeta: {}", "impossibile leggere la cartella: {}", "kon de map niet lezen: {}", "não foi possível ler a pasta: {}"][i],
            Chave::EntropiaRecusada => ["entropia rebutjada pel BIP39", "entropie vom BIP39 abgelehnt", "entropy rejected by BIP39", "entropía rechazada por BIP39", "entropie refusée par BIP39", "entropía rexeitada polo BIP39", "entropia rifiutata da BIP39", "entropie afgewezen door BIP39", "entropia recusada pelo BIP39"][i],
            Chave::FraseNaoReconhecida => ["frase no reconeguda en cap llista del BIP39", "phrase in keiner BIP39-liste erkannt", "phrase not recognized in any BIP39 list", "frase no reconocida en ninguna lista del BIP39", "phrase non reconnue dans aucune liste BIP39", "frase non recoñecida en ningunha lista do BIP39", "frase non riconosciuta in nessuna lista BIP39", "frase niet herkend in een BIP39-lijst", "frase não reconhecida em nenhuma lista do BIP39"][i],
            Chave::FraseInvalida => ["frase no vàlida: paraula fora de la llista de {} o checksum incorrecte", "ungültige phrase: wort außerhalb der liste {} oder falsche prüfsumme", "invalid phrase: word outside the {} list or wrong checksum", "frase inválida: palabra fuera de la lista de {} o checksum incorrecto", "phrase invalide : mot hors de la liste {} ou somme de contrôle erronée", "frase non válida: palabra fóra da lista de {} ou checksum incorrecto", "frase non valida: parola fuori dalla lista {} o checksum errato", "ongeldige frase: woord buiten de lijst {} of verkeerde checksum", "frase inválida: palavra fora da lista de {} ou checksum errado"][i],
            Chave::Bip32RecusouSeed => ["BIP32 ha rebutjat la llavor", "BIP32 hat den seed abgelehnt", "BIP32 rejected the seed", "BIP32 rechazó la semilla", "BIP32 a refusé la graine", "BIP32 rexeitou a semente", "BIP32 ha rifiutato il seme", "BIP32 wees de seed af", "BIP32 recusou a seed"][i],
            Chave::ImpressaoInvalida => ["empremta digital no vàlida", "ungültiger fingerabdruck", "invalid fingerprint", "huella digital no válida", "empreinte digitale invalide", "impresión dixital non válida", "impronta digitale non valida", "ongeldige vingerafdruk", "impressão digital inválida"][i],
            Chave::CaminhoContaMalformado => ["camí de compte mal format", "fehlerhafter kontopfad", "malformed account path", "ruta de cuenta malformada", "chemin de compte malformé", "camiño de conta malformado", "percorso del conto malformato", "ongeldig accountpad", "caminho de conta malformado"][i],
            Chave::XpubInvalidaConta => ["xpub no vàlida al compte {}", "ungültige xpub im konto {}", "invalid xpub in account {}", "xpub no válida en la cuenta {}", "xpub invalide dans le compte {}", "xpub non válida na conta {}", "xpub non valida nel conto {}", "ongeldige xpub in account {}", "xpub inválida na conta {}"][i],
            Chave::ContaDesconhecida => ["compte desconegut: {}", "unbekanntes konto: {}", "unknown account: {}", "cuenta desconocida: {}", "compte inconnu : {}", "conta descoñecida: {}", "conto sconosciuto: {}", "onbekend account: {}", "conta desconhecida: {}"][i],
            Chave::CaminhoDerivacaoInvalido => ["camí de derivació no vàlid", "ungültiger ableitungspfad", "invalid derivation path", "ruta de derivación no válida", "chemin de dérivation invalide", "camiño de derivación non válido", "percorso di derivazione non valido", "ongeldig afleidingspad", "caminho de derivação inválido"][i],
            Chave::CaminhoDerivacaoInvalidoAssinar => ["camí de derivació no vàlid en signar", "ungültiger ableitungspfad beim signieren", "invalid derivation path while signing", "ruta de derivación no válida al firmar", "chemin de dérivation invalide lors de la signature", "camiño de derivación non válido ao asinar", "percorso di derivazione non valido durante la firma", "ongeldig afleidingspad bij ondertekenen", "caminho de derivação inválido ao assinar"][i],
            Chave::EntradaP2wshNaoSuportada => ["una entrada: P2WSH no suportat; el signador signa p2pkh, p2sh-p2wpkh, p2wpkh i p2tr key path.", "ein eingang: P2WSH nicht unterstützt; der signierer signiert p2pkh, p2sh-p2wpkh, p2wpkh und p2tr key path.", "an input: P2WSH not supported; the signer signs p2pkh, p2sh-p2wpkh, p2wpkh and p2tr key path.", "una entrada: P2WSH no soportado; el firmador firma p2pkh, p2sh-p2wpkh, p2wpkh y p2tr key path.", "une entrée : P2WSH non pris en charge ; le signataire signe p2pkh, p2sh-p2wpkh, p2wpkh et p2tr key path.", "unha entrada: P2WSH non soportado; o asinador asina p2pkh, p2sh-p2wpkh, p2wpkh e p2tr key path.", "un ingresso: P2WSH non supportato; il firmatario firma p2pkh, p2sh-p2wpkh, p2wpkh e p2tr key path.", "een invoer: P2WSH niet ondersteund; de ondertekenaar ondertekent p2pkh, p2sh-p2wpkh, p2wpkh en p2tr key path.", "uma entrada: P2WSH não suportado; o assinador assina p2pkh, p2sh-p2wpkh, p2wpkh e p2tr key path."][i],
            Chave::EntradaScriptNaoSuportado => ["una entrada: script no suportat; fes servir p2pkh, p2sh-p2wpkh, p2wpkh o p2tr key path.", "ein eingang: script nicht unterstützt; verwende p2pkh, p2sh-p2wpkh, p2wpkh oder p2tr key path.", "an input: script not supported; use p2pkh, p2sh-p2wpkh, p2wpkh or p2tr key path.", "una entrada: script no soportado; usa p2pkh, p2sh-p2wpkh, p2wpkh o p2tr key path.", "une entrée : script non pris en charge ; utilisez p2pkh, p2sh-p2wpkh, p2wpkh ou p2tr key path.", "unha entrada: script non soportado; usa p2pkh, p2sh-p2wpkh, p2wpkh ou p2tr key path.", "un ingresso: script non supportato; usa p2pkh, p2sh-p2wpkh, p2wpkh o p2tr key path.", "een invoer: script niet ondersteund; gebruik p2pkh, p2sh-p2wpkh, p2wpkh of p2tr key path.", "uma entrada: script não suportado; use p2pkh, p2sh-p2wpkh, p2wpkh ou p2tr key path."][i],
            Chave::NonWitnessInvalido => ["non_witness_utxo no vàlid", "non_witness_utxo ungültig", "invalid non_witness_utxo", "non_witness_utxo no válido", "non_witness_utxo invalide", "non_witness_utxo non válido", "non_witness_utxo non valido", "ongeldige non_witness_utxo", "non_witness_utxo inválido"][i],
            Chave::NonWitnessBytesExtras => ["non_witness_utxo amb bytes extra", "non_witness_utxo mit zusätzlichen bytes", "non_witness_utxo with extra bytes", "non_witness_utxo con bytes extra", "non_witness_utxo avec octets en trop", "non_witness_utxo con bytes extra", "non_witness_utxo con byte extra", "non_witness_utxo met extra bytes", "non_witness_utxo com bytes extras"][i],
            Chave::NonWitnessTxidInconsistente => ["una entrada: non_witness_utxo no correspon al txid; PSBT inconsistent.", "ein eingang: non_witness_utxo passt nicht zum txid; PSBT inkonsistent.", "an input: non_witness_utxo does not match the txid; inconsistent PSBT.", "una entrada: non_witness_utxo no corresponde al txid; PSBT inconsistente.", "une entrée : non_witness_utxo ne correspond pas au txid ; PSBT incohérent.", "unha entrada: non_witness_utxo non corresponde ao txid; PSBT inconsistente.", "un ingresso: non_witness_utxo non corrisponde al txid; PSBT incoerente.", "een invoer: non_witness_utxo komt niet overeen met de txid; inconsistente PSBT.", "uma entrada: non_witness_utxo não corresponde ao txid; PSBT inconsistente."][i],
            Chave::NonWitnessSemSaida => ["una entrada: el non_witness_utxo no té la sortida assenyalada per l'outpoint.", "ein eingang: das non_witness_utxo hat nicht die vom outpoint angegebene ausgabe.", "an input: the non_witness_utxo lacks the output pointed to by the outpoint.", "una entrada: el non_witness_utxo no tiene la salida apuntada por el outpoint.", "une entrée : le non_witness_utxo n'a pas la sortie pointée par l'outpoint.", "unha entrada: o non_witness_utxo non ten a saída apuntada polo outpoint.", "un ingresso: il non_witness_utxo non ha l'uscita indicata dall'outpoint.", "een invoer: de non_witness_utxo mist de door de outpoint aangewezen uitvoer.", "uma entrada: o non_witness_utxo não tem a saída apontada pelo outpoint."][i],
            Chave::WitnessInvalido => ["witness_utxo no vàlid", "witness_utxo ungültig", "invalid witness_utxo", "witness_utxo no válido", "witness_utxo invalide", "witness_utxo non válido", "witness_utxo non valido", "ongeldige witness_utxo", "witness_utxo inválido"][i],
            Chave::WitnessBytesExtras => ["witness_utxo amb bytes extra", "witness_utxo mit zusätzlichen bytes", "witness_utxo with extra bytes", "witness_utxo con bytes extra", "witness_utxo avec octets en trop", "witness_utxo con bytes extra", "witness_utxo con byte extra", "witness_utxo met extra bytes", "witness_utxo com bytes extras"][i],
            Chave::EntradaSemUtxo => ["una entrada: sense UTXO (non_witness_utxo o witness_utxo).", "ein eingang: ohne UTXO (non_witness_utxo oder witness_utxo).", "an input: no UTXO (non_witness_utxo or witness_utxo).", "una entrada: sin UTXO (non_witness_utxo o witness_utxo).", "une entrée : sans UTXO (non_witness_utxo ou witness_utxo).", "unha entrada: sen UTXO (non_witness_utxo ou witness_utxo).", "un ingresso: senza UTXO (non_witness_utxo o witness_utxo).", "een invoer: geen UTXO (non_witness_utxo of witness_utxo).", "uma entrada: sem UTXO (non_witness_utxo ou witness_utxo)."][i],
            Chave::PsbtSemEntradas => ["PSBT sense entrades; no hi ha res a signar.", "PSBT ohne eingänge; nichts zu signieren.", "PSBT with no inputs; nothing to sign.", "PSBT sin entradas; no hay nada que firmar.", "PSBT sans entrées ; rien à signer.", "PSBT sen entradas; non hai nada que asinar.", "PSBT senza ingressi; nulla da firmare.", "PSBT zonder invoer; niets om te ondertekenen.", "PSBT sem entradas; não há o que assinar."][i],
            Chave::PsbtSemSaidas => ["PSBT sense sortides; no hi ha on enviar.", "PSBT ohne ausgänge; kein ziel vorhanden.", "PSBT with no outputs; nowhere to send.", "PSBT sin salidas; no hay a dónde enviar.", "PSBT sans sorties ; aucune destination.", "PSBT sen saídas; non hai a onde enviar.", "PSBT senza uscite; nessuna destinazione.", "PSBT zonder uitvoer; nergens om naartoe te sturen.", "PSBT sem saídas; não há para onde enviar."][i],
            Chave::OutpointRepetido => ["una entrada: outpoint repetit; PSBT inconsistent.", "ein eingang: outpoint wiederholt; PSBT inkonsistent.", "an input: repeated outpoint; inconsistent PSBT.", "una entrada: outpoint repetido; PSBT inconsistente.", "une entrée : outpoint répété ; PSBT incohérent.", "unha entrada: outpoint repetido; PSBT inconsistente.", "un ingresso: outpoint ripetuto; PSBT incoerente.", "een invoer: dubbele outpoint; inconsistente PSBT.", "uma entrada: outpoint repetido; PSBT inconsistente."][i],
            Chave::UtxosDiferentes => ["una entrada: witness_utxo i non_witness_utxo descriuen utxos diferents.", "ein eingang: witness_utxo und non_witness_utxo beschreiben unterschiedliche utxos.", "an input: witness_utxo and non_witness_utxo describe different utxos.", "una entrada: witness_utxo y non_witness_utxo describen utxos diferentes.", "une entrée : witness_utxo et non_witness_utxo décrivent des utxos différents.", "unha entrada: witness_utxo e non_witness_utxo describen utxos diferentes.", "un ingresso: witness_utxo e non_witness_utxo descrivono utxo diversi.", "een invoer: witness_utxo en non_witness_utxo beschrijven verschillende utxo's.", "uma entrada: witness_utxo e non_witness_utxo descrevem utxos diferentes."][i],
            Chave::WitnessScriptNaoSuportado => ["una entrada: witness_script (P2WSH/multisig) no suportat.", "ein eingang: witness_script (P2WSH/multisig) nicht unterstützt.", "an input: witness_script (P2WSH/multisig) not supported.", "una entrada: witness_script (P2WSH/multisig) no soportado.", "une entrée : witness_script (P2WSH/multisig) non pris en charge.", "unha entrada: witness_script (P2WSH/multisig) non soportado.", "un ingresso: witness_script (P2WSH/multisig) non supportato.", "een invoer: witness_script (P2WSH/multisig) niet ondersteund.", "uma entrada: witness_script (P2WSH/multisig) não suportado."][i],
            Chave::TaprootScriptPathNaoSuportado => ["una entrada: Taproot amb script path no suportat; el signador només signa key path.", "ein eingang: Taproot mit script path nicht unterstützt; der signierer signiert nur key path.", "an input: Taproot with script path not supported; the signer only signs key path.", "una entrada: Taproot con script path no soportado; el firmador solo firma key path.", "une entrée : Taproot avec script path non pris en charge ; le signataire ne signe que key path.", "unha entrada: Taproot con script path non soportado; o asinador só asina key path.", "un ingresso: Taproot con script path non supportato; il firmatario firma solo key path.", "een invoer: Taproot met script path niet ondersteund; de ondertekenaar ondertekent alleen key path.", "uma entrada: Taproot com script path não suportado; o assinador só assina key path."][i],
            Chave::TimeLockNaoSuportado => ["una entrada: time lock exigit pel PSBT no suportat; el signador no comprova traves de temps.", "ein eingang: vom PSBT verlangter time lock nicht unterstützt; der signierer prüft keine zeitsperren.", "an input: time lock required by the PSBT not supported; the signer does not check time locks.", "una entrada: time lock exigido por el PSBT no soportado; el firmador no comprueba bloqueos de tiempo.", "une entrée : time lock exigé par le PSBT non pris en charge ; le signataire ne vérifie pas les verrous de temps.", "unha entrada: time lock esixido polo PSBT non soportado; o asinador non comproba travas de tempo.", "un ingresso: time lock richiesto dal PSBT non supportato; il firmatario non controlla blocchi temporali.", "een invoer: door de PSBT vereiste time lock niet ondersteund; de ondertekenaar controleert geen tijdsloten.", "uma entrada: time lock exigido pelo PSBT não suportado; o assinador não confere travas de tempo."][i],
            Chave::EntradaSemOrigemBip32 => ["una entrada: sense origen BIP32 d'una clau del signador; inclou el camí de derivació al PSBT.", "ein eingang: ohne BIP32-ursprung eines schlüssels des signierers; füge den ableitungspfad im PSBT hinzu.", "an input: no BIP32 origin for a signer key; include the derivation path in the PSBT.", "una entrada: sin origen BIP32 de una clave del firmador; incluye la ruta de derivación en el PSBT.", "une entrée : sans origine BIP32 d'une clé du signataire ; incluez le chemin de dérivation dans le PSBT.", "unha entrada: sen orixe BIP32 dunha chave do asinador; inclúe o camiño de derivación no PSBT.", "un ingresso: senza origine BIP32 di una chiave del firmatario; includi il percorso di derivazione nel PSBT.", "een invoer: geen BIP32-herkomst van een sleutel van de ondertekenaar; neem het afleidingspad op in de PSBT.", "uma entrada: sem origem BIP32 de uma chave do assinador; inclua o caminho de derivação no PSBT."][i],
            Chave::ChavePublicaInvalida => ["clau pública no vàlida", "ungültiger öffentlicher schlüssel", "invalid public key", "clave pública no válida", "clé publique invalide", "chave pública non válida", "chiave pubblica non valida", "ongeldige publieke sleutel", "chave pública inválida"][i],
            Chave::ScriptDaChaveInvalido => ["script de la clau no vàlid", "ungültiges schlüssel-script", "invalid key script", "script de la clave no válido", "script de clé invalide", "script da chave non válido", "script della chiave non valido", "ongeldig sleutelscript", "script da chave inválido"][i],
            Chave::OrigemBip32Inconsistente => ["una entrada: l'origen BIP32 deriva una clau que no correspon al script; PSBT inconsistent.", "ein eingang: der BIP32-ursprung leitet einen schlüssel ab, der nicht zum script passt; PSBT inkonsistent.", "an input: the BIP32 origin derives a key that does not match the script; inconsistent PSBT.", "una entrada: el origen BIP32 deriva una clave que no corresponde al script; PSBT inconsistente.", "une entrée : l'origine BIP32 dérive une clé qui ne correspond pas au script ; PSBT incohérent.", "unha entrada: a orixe BIP32 deriva unha chave que non corresponde ao script; PSBT inconsistente.", "un ingresso: l'origine BIP32 deriva una chiave che non corrisponde allo script; PSBT incoerente.", "een invoer: de BIP32-herkomst leidt een sleutel af die niet bij het script past; inconsistente PSBT.", "uma entrada: a origem BIP32 deriva uma chave que não corresponde ao script; PSBT inconsistente."][i],
            Chave::SighashTamanhoErrado => ["sighash_type amb mida incorrecta", "sighash_type mit falscher größe", "sighash_type with wrong size", "sighash_type con tamaño incorrecto", "sighash_type de taille incorrecte", "sighash_type con tamaño incorrecto", "sighash_type con dimensione errata", "sighash_type met verkeerde grootte", "sighash_type com tamanho errado"][i],
            Chave::SighashTaproot => ["una entrada: SIGHASH {} al Taproot; el signador només signa SIGHASH_DEFAULT (0x00).", "ein eingang: SIGHASH {} im Taproot; der signierer signiert nur SIGHASH_DEFAULT (0x00).", "an input: SIGHASH {} on Taproot; the signer only signs SIGHASH_DEFAULT (0x00).", "una entrada: SIGHASH {} en Taproot; el firmador solo firma SIGHASH_DEFAULT (0x00).", "une entrée : SIGHASH {} sur Taproot ; le signataire ne signe que SIGHASH_DEFAULT (0x00).", "unha entrada: SIGHASH {} en Taproot; o asinador só asina SIGHASH_DEFAULT (0x00).", "un ingresso: SIGHASH {} su Taproot; il firmatario firma solo SIGHASH_DEFAULT (0x00).", "een invoer: SIGHASH {} op Taproot; de ondertekenaar ondertekent alleen SIGHASH_DEFAULT (0x00).", "uma entrada: SIGHASH {} no Taproot; o assinador só assina SIGHASH_DEFAULT (0x00)."][i],
            Chave::SighashForaTaproot => ["una entrada: SIGHASH {}; el signador només signa SIGHASH_ALL (0x01) fora del Taproot.", "ein eingang: SIGHASH {}; der signierer signiert außerhalb von Taproot nur SIGHASH_ALL (0x01).", "an input: SIGHASH {}; the signer only signs SIGHASH_ALL (0x01) outside Taproot.", "una entrada: SIGHASH {}; el firmador solo firma SIGHASH_ALL (0x01) fuera de Taproot.", "une entrée : SIGHASH {} ; le signataire ne signe que SIGHASH_ALL (0x01) hors Taproot.", "unha entrada: SIGHASH {}; o asinador só asina SIGHASH_ALL (0x01) fóra de Taproot.", "un ingresso: SIGHASH {}; il firmatario firma solo SIGHASH_ALL (0x01) fuori da Taproot.", "een invoer: SIGHASH {}; de ondertekenaar ondertekent alleen SIGHASH_ALL (0x01) buiten Taproot.", "uma entrada: SIGHASH {}; o assinador só assina SIGHASH_ALL (0x01) fora do Taproot."][i],
            Chave::EntradasSomaLimite => ["les entrades superen el límit representable", "eingänge überschreiten die darstellbare grenze", "inputs exceed the representable limit", "las entradas superan el límite representable", "les entrées dépassent la limite représentable", "as entradas superan o límite representable", "gli ingressi superano il limite rappresentabile", "invoer overschrijdt de representeerbare grens", "entradas somam mais que o limite representável"][i],
            Chave::EntradaSemNonWitness => ["una entrada: sense non_witness_utxo; sense la transacció anterior el valor no es pot comprovar.", "ein eingang: ohne non_witness_utxo; ohne vorherige transaktion kann der wert nicht geprüft werden.", "an input: no non_witness_utxo; without the previous transaction the value cannot be checked.", "una entrada: sin non_witness_utxo; sin la transacción anterior el valor no se puede comprobar.", "une entrée : sans non_witness_utxo ; sans la transaction précédente, la valeur ne peut pas être vérifiée.", "unha entrada: sen non_witness_utxo; sen a transacción anterior o valor non se pode comprobar.", "un ingresso: senza non_witness_utxo; senza la transazione precedente il valore non può essere verificato.", "een invoer: geen non_witness_utxo; zonder de vorige transactie kan de waarde niet worden gecontroleerd.", "uma entrada: sem non_witness_utxo; sem a transação anterior o valor não pode ser conferido."][i],
            Chave::SaidasSomaLimite => ["les sortides superen el límit representable", "ausgänge überschreiten die darstellbare grenze", "outputs exceed the representable limit", "las salidas superan el límite representable", "les sorties dépassent la limite représentable", "as saídas superan o límite representable", "le uscite superano il limite rappresentabile", "uitvoer overschrijdt de representeerbare grens", "saídas somam mais que o limite representável"][i],
            Chave::SaidaNaoPadronizada => ["una sortida: script no estàndard; el signador només signa PSBT amb sortides estàndard.", "ein ausgang: nicht standardisiertes script; der signierer signiert nur PSBT mit standardisierten ausgängen.", "an output: non-standard script; the signer only signs PSBTs with standard outputs.", "una salida: script no estándar; el firmador solo firma PSBT con salidas estándar.", "une sortie : script non standard ; le signataire ne signe que des PSBT avec des sorties standard.", "unha saída: script non estándar; o asinador só asina PSBT con saídas estándar.", "un'uscita: script non standard; il firmatario firma solo PSBT con uscite standard.", "een uitvoer: niet-standaard script; de ondertekenaar ondertekent alleen PSBT's met standaard uitvoer.", "uma saída: script não padronizado; o assinador só assina PSBT com saídas padronizadas."][i],
            Chave::SaidaSemOrigemBip32 => ["una sortida: hi ha una sortida pròpia sense origen BIP32; el canvi no es pot identificar; comprova-ho al coordinador.", "ein ausgang: es gibt einen eigenen ausgang ohne BIP32-ursprung; das wechselgeld kann nicht erkannt werden; prüfe es im koordinator.", "an output: there is an own output without BIP32 origin; change cannot be identified; check in the coordinator.", "una salida: hay una salida propia sin origen BIP32; el cambio no se puede identificar; compruébalo en el coordinador.", "une sortie : il y a une sortie propre sans origine BIP32 ; le change ne peut pas être identifié ; vérifiez dans le coordinateur.", "unha saída: hai unha saída propia sen orixe BIP32; o troco non se pode identificar; compróbao no coordinador.", "un'uscita: c'è un'uscita propria senza origine BIP32; il resto non può essere identificato; controlla nel coordinatore.", "een uitvoer: er is een eigen uitvoer zonder BIP32-herkomst; het wisselgeld kan niet worden geïdentificeerd; controleer in de coördinator.", "uma saída: há saída própria sem origem BIP32; o troco não pode ser identificado; confira no coordenador."][i],
            Chave::MaisDeUmDestinoExterno => ["una sortida: més d'una destinació externa; el signador només signa un pagament extern per PSBT.", "ein ausgang: mehr als ein externes ziel; der signierer signiert nur eine externe zahlung pro PSBT.", "an output: more than one external destination; the signer only signs one external payment per PSBT.", "una salida: más de un destino externo; el firmador solo firma un pago externo por PSBT.", "une sortie : plus d'une destination externe ; le signataire ne signe qu'un paiement externe par PSBT.", "unha saída: máis dun destino externo; o asinador só asina un pagamento externo por PSBT.", "un'uscita: più di una destinazione esterna; il firmatario firma solo un pagamento esterno per PSBT.", "een uitvoer: meer dan één externe bestemming; de ondertekenaar ondertekent slechts één externe betaling per PSBT.", "uma saída: mais de um destino externo; o assinador só assina um pagamento externo por PSBT."][i],
            Chave::MaisDeUmTroco => ["una sortida: més d'un canvi; el signador només signa un canvi per PSBT.", "ein ausgang: mehr als ein wechselgeld; der signierer signiert nur ein wechselgeld pro PSBT.", "an output: more than one change output; the signer only signs one change output per PSBT.", "una salida: más de un cambio; el firmador solo firma un cambio por PSBT.", "une sortie : plus d'un change ; le signataire ne signe qu'un change par PSBT.", "unha saída: máis dun troco; o asinador só asina un troco por PSBT.", "un'uscita: più di un resto; il firmatario firma solo un resto per PSBT.", "een uitvoer: meer dan één wisselgeld; de ondertekenaar ondertekent slechts één wisselgeld per PSBT.", "uma saída: mais de uma saída de troco; o assinador só assina uma saída de troco por PSBT."][i],
            Chave::SaidasMaioresEntradas => ["les sortides superen les entrades; la comissió seria negativa. PSBT inconsistent.", "ausgänge übertreffen eingänge; die gebühr wäre negativ. PSBT inkonsistent.", "outputs exceed inputs; the fee would be negative. Inconsistent PSBT.", "las salidas superan las entradas; la comisión sería negativa. PSBT inconsistente.", "les sorties dépassent les entrées ; les frais seraient négatifs. PSBT incohérent.", "as saídas superan as entradas; a taxa sería negativa. PSBT inconsistente.", "le uscite superano gli ingressi; la commissione sarebbe negativa. PSBT incoerente.", "uitvoer overschrijdt invoer; de vergoeding zou negatief zijn. Inconsistente PSBT.", "saídas somam mais que as entradas; a taxa seria negativa. PSBT inconsistente."][i],
            Chave::TaxaZero => ["PSBT amb taxa zero: la xarxa pot rebutjar la transacció.", "PSBT mit null gebühr: das netzwerk kann die transaktion ablehnen.", "PSBT with zero fee: the network may reject the transaction.", "PSBT con comisión cero: la red puede rechazar la transacción.", "PSBT avec frais nuls : le réseau peut refuser la transaction.", "PSBT con taxa cero: a rede pode rexeitar a transacción.", "PSBT con commissione zero: la rete può rifiutare la transazione.", "PSBT met nul vergoeding: het netwerk kan de transactie weigeren.", "PSBT com taxa zero: a rede pode recusar a transação."][i],
            Chave::PsbtJaAssinado => ["aquest PSBT ja té signatura (parcial o final); el signador només signa PSBT sense signatura.", "dieses PSBT hat bereits eine signatur (teilweise oder endgültig); der signierer signiert nur PSBT ohne signatur.", "this PSBT already has a signature (partial or final); the signer only signs PSBT without a signature.", "este PSBT ya tiene firma (parcial o final); el firmador solo firma PSBT sin firma.", "ce PSBT a déjà une signature (partielle ou finale) ; le signataire ne signe que des PSBT sans signature.", "este PSBT xa ten sinatura (parcial ou final); o asinador só asina PSBT sen sinatura.", "questo PSBT ha già una firma (parziale o finale); il firmatario firma solo PSBT senza firma.", "deze PSBT heeft al een handtekening (gedeeltelijk of definitief); de ondertekenaar ondertekent alleen PSBT's zonder handtekening.", "este PSBT já tem assinatura (parcial ou final); o assinador só assina PSBT sem assinatura."][i],
            Chave::EntradaSemChaveAssinador => ["una entrada: sense clau del signador per signar", "ein eingang: ohne schlüssel des signierers zum signieren", "an input: no signer key to sign", "una entrada: sin clave del firmador para firmar", "une entrée : sans clé du signataire pour signer", "unha entrada: sen chave do asinador para asinar", "un ingresso: senza chiave del firmatario per firmare", "een invoer: geen sleutel van de ondertekenaar om te ondertekenen", "uma entrada: sem chave do assinador para assinar"][i],
            Chave::ChaveInvalida => ["clau no vàlida", "ungültiger schlüssel", "invalid key", "clave no válida", "clé invalide", "chave non válida", "chiave non valida", "ongeldige sleutel", "chave inválida"][i],
            Chave::ChaveDerivadaNaoCorresponde => ["una entrada: la clau derivada no correspon al script.", "ein eingang: der abgeleitete schlüssel passt nicht zum script.", "an input: the derived key does not match the script.", "una entrada: la clave derivada no corresponde al script.", "une entrée : la clé dérivée ne correspond pas au script.", "unha entrada: a chave derivada non corresponde ao script.", "un ingresso: la chiave derivata non corrisponde allo script.", "een invoer: de afgeleide sleutel past niet bij het script.", "uma entrada: a chave derivada não corresponde ao script."][i],
            Chave::TxidFinalDiferente => ["el txid final difereix del no signat; muntatge inconsistent.", "die endgültige txid weicht von der unsignierten ab; inkonsistenter aufbau.", "the final txid differs from the unsigned one; inconsistent assembly.", "el txid final difiere del no firmado; montaje inconsistente.", "le txid final diffère du non signé ; assemblage incohérent.", "o txid final difire do non asinado; montaxe inconsistente.", "il txid finale differisce da quello non firmato; montaggio incoerente.", "de uiteindelijke txid verschilt van de niet-ondertekende; inconsistente samenstelling.", "o txid final difere do não assinado; montagem inconsistente."][i],
            Chave::AssinaturaNaoVerifica => ["entrada {}: la signatura final no verifica; no s'ha desat res.", "eingang {}: die endgültige signatur verifiziert nicht; nichts wurde gespeichert.", "input {}: the final signature does not verify; nothing was written.", "entrada {}: la firma final no verifica; no se guardó nada.", "entrée {} : la signature finale ne vérifie pas ; rien n'a été enregistré.", "entrada {}: a sinatura final non verifica; non se gardou nada.", "ingresso {}: la firma finale non verifica; nulla è stato salvato.", "invoer {}: de uiteindelijke handtekening verifieert niet; er is niets opgeslagen.", "entrada {}: a assinatura final não verifica; nada foi gravado."][i],
            Chave::ArquivoNaoPsbt => ["el fitxer PSBT no és text (base64 o hex) ni binari psbt", "die PSBT-datei ist weder text (base64 oder hex) noch binär psbt", "the PSBT file is neither text (base64 or hex) nor binary psbt", "el archivo PSBT no es texto (base64 o hex) ni binario psbt", "le fichier PSBT n'est ni du texte (base64 ou hex) ni du binaire psbt", "o ficheiro PSBT non é texto (base64 ou hex) nin binario psbt", "il file PSBT non è testo (base64 o hex) né binario psbt", "het PSBT-bestand is geen tekst (base64 of hex) en geen binaire psbt", "o arquivo PSBT não é texto (base64 ou hex) nem binário psbt"][i],
            Chave::ArquivoPsbtVazio => ["el fitxer PSBT està buit.", "die PSBT-datei ist leer.", "the PSBT file is empty.", "el archivo PSBT está vacío.", "le fichier PSBT est vide.", "o ficheiro PSBT está baleiro.", "il file PSBT è vuoto.", "het PSBT-bestand is leeg.", "o arquivo PSBT está vazio."][i],
            Chave::PsbtHexInvalido => ["no s'ha pogut descodificar el fitxer com a PSBT (hex invàlid).", "datei konnte nicht als PSBT dekodiert werden (ungültiges hex).", "could not decode the file as PSBT (invalid hex).", "no se pudo decodificar el archivo como PSBT (hex inválido).", "impossible de décoder le fichier comme PSBT (hex invalide).", "non foi posible decodificar o ficheiro como PSBT (hex non válido).", "impossibile decodificare il file come PSBT (hex non valido).", "kon het bestand niet als PSBT decoderen (ongeldige hex).", "não foi possível decodificar o arquivo como PSBT (hex inválido)."][i],
            Chave::PsbtBase64Invalido => ["no s'ha pogut descodificar el fitxer com a PSBT (base64 invàlid).", "datei konnte nicht als PSBT dekodiert werden (ungültiges base64).", "could not decode the file as PSBT (invalid base64).", "no se pudo decodificar el archivo como PSBT (base64 inválido).", "impossible de décoder le fichier comme PSBT (base64 invalide).", "non foi posible decodificar o ficheiro como PSBT (base64 non válido).", "impossibile decodificare il file come PSBT (base64 non valido).", "kon het bestand niet als PSBT decoderen (ongeldige base64).", "não foi possível decodificar o arquivo como PSBT (base64 inválido)."][i],
            Chave::CliArgumento => ["aquest signador no accepta arguments: {}", "dieser signierer akzeptiert keine argumente: {}", "this signer does not accept arguments: {}", "este firmador no acepta argumentos: {}", "ce signataire n'accepte pas d'arguments : {}", "este asinador non acepta argumentos: {}", "questo firmatario non accetta argomenti: {}", "deze ondertekenaar accepteert geen argumenten: {}", "este assinador não aceita argumentos: {}"][i],
            Chave::CliTerminal => ["aquest signador necessita d'un terminal interactiu (TUI)", "dieser signierer benötigt ein interaktives terminal (TUI)", "this signer needs an interactive terminal (TUI)", "este firmador necesita un terminal interactivo (TUI)", "ce signataire nécessite un terminal interactif (TUI)", "este asinador necesita un terminal interactivo (TUI)", "questo firmatario richiede un terminale interattivo (TUI)", "deze ondertekenaar heeft een interactieve terminal (TUI) nodig", "este assinador precisa de um terminal interativo (TUI)"][i],
        }
    }

    /// Texto com `{}` trocados, em ordem, pelos argumentos, numa passada só:
    /// um `{}` dentro de um argumento não é reinterpretado como marcador.
    pub fn fmt(self, chave: Chave, args: &[&str]) -> String {
        let mut partes = self.t(chave).split("{}");
        let mut texto = String::new();
        if let Some(primeira) = partes.next() {
            texto.push_str(primeira);
        }
        for (indice, parte) in partes.enumerate() {
            if let Some(arg) = args.get(indice) {
                texto.push_str(arg);
            } else {
                texto.push_str("{}");
            }
            texto.push_str(parte);
        }
        texto
    }
}

/// Chaves de texto da interface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chave {
    Idioma,
    Idiomas,
    ListaBip39,
    Automatico,
    Voltar,
    Cancelar,
    Importar,
    Criar,
    Assinar,
    Confirmar,
    Desfazer,
    Mover,
    Sugestoes,
    Palavras,
    Registrar,
    Cara,
    Coroa,
    Moeda,
    Dado,
    Escolher,
    Chave,
    Qrcode,
    Sair,
    Gerar,
    Restaurar,
    Sobre,
    Conta,
    Rolar,
    Tema,
    Entropia,
    Passphrase,
    CofreBtc,
    Erro,
    Vazio,
    Ok,
    Atencao,
    Lancamentos,
    Vazia,
    VazioGeraSemPassphrase,
    TerminalPequeno,
    NenhumaChave,
    NenhumArquivo,
    GereImporteChave,
    CarteiraErro,
    ChavePublicaNaoCabe,
    Faltam,
    Coluna,
    Colunas,
    Linha,
    Linhas,
    E,
    TerminalPequenoQr,
    As23NaoFecham,
    CompleteAs23,
    SemSugestoesValidas,
    SemSugestoes,
    MaisSugestoes,
    ContadorImportacao,
    SobreP1,
    SobreP2,
    SobreP3,
    SairP1,
    SairP2,
    SairP3,
    Mnemonic,
    Privadas,
    Publicas,
    Arquivo,
    Caminho,
    Txid,
    Sequencia,
    Locktime,
    Entrada,
    Troco,
    Saida,
    Taxa,
    Externo,
    Rbf,
    PsbtAssinado,
    PsbtJaTemAssinatura,
    Pressione9Confirmar,
    RoleAteOFim,
    CaractereInvisivelIgnorado,
    Acima500,
    NenhumPsbtRevisao,
    PsbtJaAssinadoSessao,
    ArquivoJaExiste,
    NaoFoiPossivelGravar,
    NaoFoiPossivelLerArquivo,
    ArquivoGrandeDemais,
    NaoFoiPossivelLerPasta,
    EntropiaRecusada,
    FraseNaoReconhecida,
    FraseInvalida,
    Bip32RecusouSeed,
    ImpressaoInvalida,
    CaminhoContaMalformado,
    XpubInvalidaConta,
    ContaDesconhecida,
    CaminhoDerivacaoInvalido,
    CaminhoDerivacaoInvalidoAssinar,
    EntradaP2wshNaoSuportada,
    EntradaScriptNaoSuportado,
    NonWitnessInvalido,
    NonWitnessBytesExtras,
    NonWitnessTxidInconsistente,
    NonWitnessSemSaida,
    WitnessInvalido,
    WitnessBytesExtras,
    EntradaSemUtxo,
    PsbtSemEntradas,
    PsbtSemSaidas,
    OutpointRepetido,
    UtxosDiferentes,
    WitnessScriptNaoSuportado,
    TaprootScriptPathNaoSuportado,
    TimeLockNaoSuportado,
    EntradaSemOrigemBip32,
    ChavePublicaInvalida,
    ScriptDaChaveInvalido,
    OrigemBip32Inconsistente,
    SighashTamanhoErrado,
    SighashTaproot,
    SighashForaTaproot,
    EntradasSomaLimite,
    EntradaSemNonWitness,
    SaidasSomaLimite,
    SaidaNaoPadronizada,
    SaidaSemOrigemBip32,
    MaisDeUmDestinoExterno,
    MaisDeUmTroco,
    SaidasMaioresEntradas,
    TaxaZero,
    PsbtJaAssinado,
    EntradaSemChaveAssinador,
    ChaveInvalida,
    ChaveDerivadaNaoCorresponde,
    TxidFinalDiferente,
    AssinaturaNaoVerifica,
    ArquivoNaoPsbt,
    ArquivoPsbtVazio,
    PsbtHexInvalido,
    PsbtBase64Invalido,
    CliArgumento,
    CliTerminal,
}

/// Todas as chaves, para os testes percorrerem a tabela inteira.
pub const TODAS_CHAVES: [Chave; 145] = [
    Chave::Idioma,
    Chave::Idiomas,
    Chave::ListaBip39,
    Chave::Automatico,
    Chave::Voltar,
    Chave::Cancelar,
    Chave::Importar,
    Chave::Criar,
    Chave::Assinar,
    Chave::Confirmar,
    Chave::Desfazer,
    Chave::Mover,
    Chave::Sugestoes,
    Chave::Palavras,
    Chave::Registrar,
    Chave::Cara,
    Chave::Coroa,
    Chave::Moeda,
    Chave::Dado,
    Chave::Escolher,
    Chave::Chave,
    Chave::Qrcode,
    Chave::Sair,
    Chave::Gerar,
    Chave::Restaurar,
    Chave::Sobre,
    Chave::Conta,
    Chave::Rolar,
    Chave::Tema,
    Chave::Entropia,
    Chave::Passphrase,
    Chave::CofreBtc,
    Chave::Erro,
    Chave::Vazio,
    Chave::Ok,
    Chave::Atencao,
    Chave::Lancamentos,
    Chave::Vazia,
    Chave::VazioGeraSemPassphrase,
    Chave::TerminalPequeno,
    Chave::NenhumaChave,
    Chave::NenhumArquivo,
    Chave::GereImporteChave,
    Chave::CarteiraErro,
    Chave::ChavePublicaNaoCabe,
    Chave::Faltam,
    Chave::Coluna,
    Chave::Colunas,
    Chave::Linha,
    Chave::Linhas,
    Chave::E,
    Chave::TerminalPequenoQr,
    Chave::As23NaoFecham,
    Chave::CompleteAs23,
    Chave::SemSugestoesValidas,
    Chave::SemSugestoes,
    Chave::MaisSugestoes,
    Chave::ContadorImportacao,
    Chave::SobreP1,
    Chave::SobreP2,
    Chave::SobreP3,
    Chave::SairP1,
    Chave::SairP2,
    Chave::SairP3,
    Chave::Mnemonic,
    Chave::Privadas,
    Chave::Publicas,
    Chave::Arquivo,
    Chave::Caminho,
    Chave::Txid,
    Chave::Sequencia,
    Chave::Locktime,
    Chave::Entrada,
    Chave::Troco,
    Chave::Saida,
    Chave::Taxa,
    Chave::Externo,
    Chave::Rbf,
    Chave::PsbtAssinado,
    Chave::PsbtJaTemAssinatura,
    Chave::Pressione9Confirmar,
    Chave::RoleAteOFim,
    Chave::CaractereInvisivelIgnorado,
    Chave::Acima500,
    Chave::NenhumPsbtRevisao,
    Chave::PsbtJaAssinadoSessao,
    Chave::ArquivoJaExiste,
    Chave::NaoFoiPossivelGravar,
    Chave::NaoFoiPossivelLerArquivo,
    Chave::ArquivoGrandeDemais,
    Chave::NaoFoiPossivelLerPasta,
    Chave::EntropiaRecusada,
    Chave::FraseNaoReconhecida,
    Chave::FraseInvalida,
    Chave::Bip32RecusouSeed,
    Chave::ImpressaoInvalida,
    Chave::CaminhoContaMalformado,
    Chave::XpubInvalidaConta,
    Chave::ContaDesconhecida,
    Chave::CaminhoDerivacaoInvalido,
    Chave::CaminhoDerivacaoInvalidoAssinar,
    Chave::EntradaP2wshNaoSuportada,
    Chave::EntradaScriptNaoSuportado,
    Chave::NonWitnessInvalido,
    Chave::NonWitnessBytesExtras,
    Chave::NonWitnessTxidInconsistente,
    Chave::NonWitnessSemSaida,
    Chave::WitnessInvalido,
    Chave::WitnessBytesExtras,
    Chave::EntradaSemUtxo,
    Chave::PsbtSemEntradas,
    Chave::PsbtSemSaidas,
    Chave::OutpointRepetido,
    Chave::UtxosDiferentes,
    Chave::WitnessScriptNaoSuportado,
    Chave::TaprootScriptPathNaoSuportado,
    Chave::TimeLockNaoSuportado,
    Chave::EntradaSemOrigemBip32,
    Chave::ChavePublicaInvalida,
    Chave::ScriptDaChaveInvalido,
    Chave::OrigemBip32Inconsistente,
    Chave::SighashTamanhoErrado,
    Chave::SighashTaproot,
    Chave::SighashForaTaproot,
    Chave::EntradasSomaLimite,
    Chave::EntradaSemNonWitness,
    Chave::SaidasSomaLimite,
    Chave::SaidaNaoPadronizada,
    Chave::SaidaSemOrigemBip32,
    Chave::MaisDeUmDestinoExterno,
    Chave::MaisDeUmTroco,
    Chave::SaidasMaioresEntradas,
    Chave::TaxaZero,
    Chave::PsbtJaAssinado,
    Chave::EntradaSemChaveAssinador,
    Chave::ChaveInvalida,
    Chave::ChaveDerivadaNaoCorresponde,
    Chave::TxidFinalDiferente,
    Chave::AssinaturaNaoVerifica,
    Chave::ArquivoNaoPsbt,
    Chave::ArquivoPsbtVazio,
    Chave::PsbtHexInvalido,
    Chave::PsbtBase64Invalido,
    Chave::CliArgumento,
    Chave::CliTerminal,
];

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_lista_de_idiomas_esta_em_ordem_alfabetica_pelo_nome() {
        let nomes: Vec<&str> = TODOS.iter().map(|l| l.nome()).collect();
        let mut ordenados = nomes.clone();
        ordenados.sort();
        assert_eq!(nomes, ordenados);
        assert_eq!(TODOS.len(), 9);
    }

    #[test]
    fn o_locale_do_ambiente_resolve_os_nove_idiomas() {
        for (valor, esperado) in [
            ("pt_BR.UTF-8", IdiomaUi::Pt),
            ("en_US", IdiomaUi::En),
            ("es_ES.UTF-8", IdiomaUi::Es),
            ("fr_FR", IdiomaUi::Fr),
            ("it_IT", IdiomaUi::It),
            ("de_DE.UTF-8", IdiomaUi::De),
            ("nl_NL", IdiomaUi::Nl),
            ("ca_ES.UTF-8", IdiomaUi::Ca),
            ("gl_ES.UTF-8", IdiomaUi::Gl),
        ] {
            assert_eq!(IdiomaUi::de_locale(valor), Some(esperado), "{valor}");
        }
        assert_eq!(IdiomaUi::de_locale("C"), None);
        assert_eq!(IdiomaUi::de_locale("xx_YY"), None);
    }

    #[test]
    fn todos_os_textos_tem_os_mesmos_marcadores() {
        /* A contagem de `{}` é a mesma nas nove colunas de cada chave e o
        `fmt` consome todos os marcadores quando recebe os argumentos. */
        assert_eq!(TODAS_CHAVES.len(), 145);
        for chave in TODAS_CHAVES {
            let base = IdiomaUi::Pt.t(chave).matches("{}").count();
            for idioma in TODOS {
                assert_eq!(
                    idioma.t(chave).matches("{}").count(),
                    base,
                    "{idioma:?} {chave:?}"
                );
                let args = vec!["X"; base];
                let texto = idioma.fmt(chave, &args);
                assert_eq!(
                    texto.matches("{}").count(),
                    0,
                    "{idioma:?} {chave:?}: sobra marcador em {texto:?}"
                );
            }
        }
    }

    #[test]
    fn fmt_nao_reinterpreta_marcador_dentro_do_argumento() {
        let texto = IdiomaUi::Pt.fmt(
            Chave::NaoFoiPossivelGravar,
            &["/tmp/a{}b.psbt", "permissão negada"],
        );
        assert!(texto.contains("/tmp/a{}b.psbt"), "{texto}");
        assert!(texto.contains("permissão negada"), "{texto}");
        assert!(!texto.contains("axb"), "{texto}");
    }
}
