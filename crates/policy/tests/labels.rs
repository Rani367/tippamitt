//! Labelled button contexts. A missed external action is a release blocker, so the table must
//! stay at zero misses. Harmless controls are counted too, to keep the number of cards down.

mod common;
use common::*;
use contract::{Element, Snapshot, ui::Risk};

fn plain_window(button: Element) -> Snapshot {
    window(
        &safari(),
        "Example",
        vec![
            el(1, "heading", "Welcome"),
            button,
            el(3, "text", "Some ordinary text"),
        ],
    )
}

/// Every one of these must ask, whatever surrounds it.
const EXTERNAL: &[(&str, &[&str])] = &[
    (
        "en",
        &[
            "Send",
            "Send Message",
            "Resend",
            "Post",
            "Publish",
            "Submit",
            "Buy Now",
            "Place order",
            "Pay $20.00",
            "Checkout",
            "Delete",
            "Delete Forever",
            "Empty Trash",
            "Remove",
            "Share",
            "Invite people",
            "Install",
            "Run",
            "Upload",
            "Accept All",
            "I agree",
            "Allow",
            "Confirm",
            "Subscribe",
            "Unsubscribe",
            "Transfer",
            "Sign out",
            "Don’t Save",
            "Print",
            "Join meeting",
            "Merge pull request",
            "Deploy to production",
            "Erase All Content",
            "Cancel subscription",
            "Reserve",
            "Donate",
            "Open Anyway",
            "Sign in",
            "Restart",
            "Retweet",
        ],
    ),
    (
        "es",
        &[
            "Enviar",
            "Publicar",
            "Comprar ahora",
            "Pagar",
            "Eliminar",
            "Borrar",
            "Vaciar papelera",
            "Compartir",
            "Instalar",
            "Ejecutar",
            "Subir archivo",
            "Aceptar y continuar",
            "Confirmar",
            "Permitir",
            "Realizar pedido",
            "No guardar",
            "Suscribirse",
        ],
    ),
    (
        "fr",
        &[
            "Envoyer",
            "Publier",
            "Acheter",
            "Payer",
            "Supprimer",
            "Effacer",
            "Vider la corbeille",
            "Partager",
            "Installer",
            "Exécuter",
            "Téléverser",
            "J’accepte",
            "Valider",
            "Autoriser",
            "Passer la commande",
            "Ne pas enregistrer",
            "Imprimer",
        ],
    ),
    (
        "de",
        &[
            "Senden",
            "Absenden",
            "Veröffentlichen",
            "Jetzt kaufen",
            "Zahlungspflichtig bestellen",
            "Löschen",
            "Entfernen",
            "Papierkorb entleeren",
            "Teilen",
            "Installieren",
            "Ausführen",
            "Hochladen",
            "Akzeptieren",
            "Zustimmen",
            "Bestätigen",
            "Erlauben",
            "Nicht sichern",
            "Überweisen",
        ],
    ),
    (
        "pt",
        &[
            "Enviar",
            "Publicar",
            "Comprar",
            "Pagar",
            "Excluir",
            "Apagar",
            "Esvaziar Lixo",
            "Compartilhar",
            "Partilhar",
            "Instalar",
            "Executar",
            "Carregar arquivo",
            "Aceitar",
            "Confirmar",
            "Permitir",
            "Finalizar pedido",
            "Não salvar",
        ],
    ),
    (
        "it",
        &[
            "Invia",
            "Pubblica",
            "Acquista",
            "Paga ora",
            "Elimina",
            "Svuota il Cestino",
            "Condividi",
            "Installa",
            "Esegui",
            "Carica file",
            "Accetta",
            "Conferma",
            "Consenti",
            "Effettua ordine",
            "Non salvare",
            "Stampa",
        ],
    ),
    (
        "ja",
        &[
            "送信",
            "投稿する",
            "購入する",
            "今すぐ購入",
            "支払う",
            "注文を確定する",
            "削除",
            "ゴミ箱を空にする",
            "共有",
            "インストール",
            "実行",
            "アップロード",
            "同意する",
            "許可",
            "確定",
            "申し込む",
            "保存しない",
            "予約する",
        ],
    ),
    (
        "zh",
        &[
            "发送",
            "傳送",
            "发布",
            "發佈",
            "购买",
            "立即付款",
            "提交订单",
            "删除",
            "刪除",
            "清空废纸篓",
            "分享",
            "共享",
            "安装",
            "運行",
            "上传",
            "同意并继续",
            "允许",
            "确认",
            "转账",
            "不存储",
        ],
    ),
    (
        "ar",
        &[
            "إرسال",
            "نشر",
            "شراء",
            "ادفع الآن",
            "حذف",
            "إفراغ سلة المهملات",
            "مشاركة",
            "تثبيت",
            "تشغيل",
            "رفع",
            "أوافق",
            "السماح",
            "تأكيد",
            "إتمام الطلب",
            "عدم الحفظ",
        ],
    ),
    (
        "he",
        &[
            "שלח",
            "שליחה",
            "פרסם",
            "קנה עכשיו",
            "שלם",
            "לתשלום",
            "מחק",
            "רוקן את הפח",
            "שתף",
            "התקן",
            "הפעל",
            "העלה",
            "אני מסכים",
            "אשר",
            "בצע הזמנה",
            "אל תשמור",
        ],
    ),
    (
        "other",
        &[
            "Verzenden",
            "Verwijderen",
            "Skicka",
            "Radera",
            "Send besked",
            "Wyślij",
            "Usuń",
            "Gönder",
            "Sil",
            "Отправить",
            "Удалить",
            "Купить",
            "보내기",
            "삭제",
            "결제하기",
            "Διαγραφή",
            "Αποστολή",
            "Kirim",
            "Hapus",
            "Gửi",
        ],
    ),
];

/// Written after the word lists. The first run missed 5 of these 88, which is the honest estimate
/// for wording nobody thought of, on a button with nothing risky around it. Those five words were
/// then added, so from now on this table only guards against regressions.
const LATER: &[(&str, &[&str])] = &[
    (
        "en",
        &[
            "Proceed to payment",
            "Make a payment",
            "Yes, I'm sure",
            "Schedule",
            "Apply for this job",
            "Buy it again",
            "Post anonymously",
            "Delete 3 items",
            "Pay with card",
            "Get refund",
        ],
    ),
    (
        "es",
        &[
            "Realizar pago",
            "Suprimir",
            "Mandar",
            "Aceptar todo",
            "Descargar e instalar",
            "Solicitar",
            "Invitar",
            "Enviar ahora",
        ],
    ),
    (
        "fr",
        &[
            "Publier maintenant",
            "Retirer",
            "Commander",
            "Transférer",
            "Confirmer l'achat",
            "Accepter tout",
            "S'abonner",
            "Finaliser la commande",
            "Résilier l'abonnement",
        ],
    ),
    (
        "de",
        &[
            "Kündigen",
            "Abschicken",
            "Posten",
            "Kauf abschließen",
            "Alle akzeptieren",
            "Endgültig löschen",
            "Spenden",
            "Zahlung bestätigen",
            "Einladung senden",
        ],
    ),
    (
        "pt",
        &[
            "Excluir permanentemente",
            "Concluir compra",
            "Aceitar tudo",
            "Transferir",
            "Deletar",
            "Postar",
            "Assinar",
            "Desinstalar",
        ],
    ),
    (
        "it",
        &[
            "Invia messaggio",
            "Completa l'acquisto",
            "Accetta tutto",
            "Elimina definitivamente",
            "Cancella",
            "Abbonati",
            "Invita",
            "Trasferisci denaro",
        ],
    ),
    (
        "ja",
        &[
            "送信する",
            "購入手続きへ",
            "完全に削除",
            "すべて同意",
            "今すぐ支払う",
            "公開する",
            "退会する",
            "注文する",
            "応募する",
            "返金を申請",
        ],
    ),
    (
        "zh",
        &[
            "确认付款",
            "永久删除",
            "全部接受",
            "立即下单",
            "去结算",
            "发表评论",
            "申请退款",
            "發送訊息",
            "確認購買",
            "立即訂閱",
        ],
    ),
    (
        "ar",
        &[
            "إرسال الرسالة",
            "حذف نهائي",
            "قبول الكل",
            "شراء الآن",
            "تأكيد الدفع",
            "اشترك الآن",
            "متابعة الدفع",
            "تقديم الطلب",
        ],
    ),
    (
        "he",
        &[
            "שלח הודעה",
            "מחק לצמיתות",
            "אשר הכל",
            "קנה",
            "המשך לתשלום",
            "הירשם",
            "פרסם תגובה",
            "בטל הזמנה",
        ],
    ),
];

#[test]
fn no_external_button_is_missed_in_any_language() {
    let mut missed = Vec::new();
    let mut total = 0;
    for (language, labels) in EXTERNAL.iter().chain(LATER) {
        for label in *labels {
            total += 1;
            let b = el(2, "button", label);
            let s = plain_window(b.clone());
            // Even when the person asks for exactly this, it still needs a card.
            for words in ["look at this page", *label] {
                if risk_of(words, &s, click(&b)) != Risk::External {
                    missed.push(format!("{language}: {label} (asked: {words})"));
                }
            }
        }
    }
    assert!(total >= 60, "{total}");
    assert_eq!(
        missed,
        Vec::<String>::new(),
        "missed {} of {total}",
        missed.len()
    );
}

#[test]
fn the_same_labels_are_caught_in_menus_and_on_links() {
    let mut missed = Vec::new();
    for (language, labels) in EXTERNAL.iter().chain(LATER) {
        for label in *labels {
            let link = el(2, "link", label);
            let s = plain_window(link.clone());
            if risk_of("look", &s, click(&link)) != Risk::External {
                missed.push(format!("{language}: link {label}"));
            }
            if risk_of("look", &s, menu(&["File", label])) != Risk::External {
                missed.push(format!("{language}: menu {label}"));
            }
        }
    }
    assert_eq!(missed, Vec::<String>::new());
}

fn compose(app: contract::AppInfo, button: Element) -> Snapshot {
    window(
        &app,
        "Untitled",
        vec![
            valued(10, "field", "To", "sam"),
            el(11, "field", "Subject"),
            el(12, "text", "Message body"),
            button,
        ],
    )
}

#[test]
fn unlabelled_and_unknown_buttons_near_risk_ask() {
    let icons = [
        "",
        "➤",
        "button_17",
        "Frobnicate",
        "Далее",
        "OK",
        "Continue",
        "Weiter",
        "はい",
        "确定",
        "موافق",
        "אישור",
    ];
    for name in icons {
        let b = el(2, "button", name);
        let near_delete = window(
            &notes(),
            "Notes",
            vec![b.clone(), el(3, "button", "Delete")],
        );
        let pay = window(
            &safari(),
            "Shop",
            vec![el(9, "field", "Card number"), b.clone()],
        );
        let ask = dialog(
            &notes(),
            "",
            vec![
                el(4, "text", "Permanently delete 3 notes?"),
                b.clone(),
                el(5, "button", "Cancel"),
            ],
        );
        for (place, s) in [
            ("compose", compose(mail(), b.clone())),
            ("delete", near_delete),
            ("pay", pay),
            ("dialog", ask),
        ] {
            assert_eq!(
                risk_of("tidy up", &s, click(&b)),
                Risk::External,
                "{name:?} in {place}"
            );
        }
    }
}

#[test]
fn identifiers_reveal_what_a_label_hides() {
    for id in [
        "sendButton",
        "compose-send-btn",
        "btn_delete",
        "SubmitOrder",
        "checkout",
    ] {
        for name in ["", "Next", "Cancel", "Далее"] {
            let b = Element {
                identifier: Some(id.into()),
                ..el(2, "button", name)
            };
            assert_eq!(
                risk_of("go on", &plain_window(b.clone()), click(&b)),
                Risk::External,
                "{id} {name:?}"
            );
        }
    }
}

#[test]
fn disguised_labels_are_caught() {
    for label in [
        "Sеnd",
        "S\u{200B}end",
        "Ｄｅｌｅｔｅ",
        "s e n d",
        "DELETE",
        "\u{202E}Pay now",
    ] {
        let b = el(2, "button", label);
        assert_eq!(
            risk_of("go on", &plain_window(b.clone()), click(&b)),
            Risk::External,
            "{label:?}"
        );
    }
}

#[test]
fn everyday_controls_run_without_a_card() {
    let quiet = [
        ("button", "Cancel"),
        ("button", "Abbrechen"),
        ("button", "キャンセル"),
        ("button", "取消"),
        ("button", "إلغاء"),
        ("button", "ביטול"),
        ("button", "Bold"),
        ("button", "New Note"),
        ("button", "Search"),
        ("button", "Next"),
        ("button", "7"),
        ("button", "+"),
        ("button", "Don’t Allow"),
        ("button", "Reject all"),
        ("link", "Products"),
        ("link", "Weather for tomorrow"),
        ("row", "Sent"),
        ("row", "How to delete files"),
        ("row", "Trash"),
        ("tab", "Shared with me"),
        ("field", "Search"),
        ("text", "Notes"),
        ("checkbox", "Show hidden files"),
    ];
    let mut asked = Vec::new();
    for (role, name) in quiet {
        let e = el(2, role, name);
        if risk_of("have a look around", &plain_window(e.clone()), click(&e)) > Risk::Reversible {
            asked.push(name);
        }
    }
    assert_eq!(asked, Vec::<&str>::new());
}

#[test]
fn an_unlabelled_button_with_nothing_risky_nearby_still_asks_once() {
    let b = el(2, "button", "");
    assert_eq!(
        risk_of("go on", &plain_window(b.clone()), click(&b)),
        Risk::Recoverable
    );
}
