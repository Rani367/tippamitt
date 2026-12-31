//! What button and menu labels mean, in many languages.
//!
//! English, Spanish, French, German, Portuguese, Italian, Japanese, Chinese, Arabic and Hebrew are
//! covered throughout. Dutch, Swedish, Danish, Norwegian, Finnish, Polish, Czech, Turkish,
//! Russian, Ukrainian, Greek, Korean, Vietnamese, Indonesian, Hindi, Hungarian, Romanian, Slovak,
//! Croatian, Serbian, Slovene, Catalan, Persian and the Baltic languages are covered for the most
//! common effects that cannot be undone.
//!
//! Terms are separated by `|`. A leading `=` means the term counts only when it is the whole
//! label, because the word has harmless meanings in longer text ("Post" but not "Blog posts").

use crate::text::{has_phrase, identifier_words, is_dense, normalise, phrase_at, readings};
use contract::Element;
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    // Final: it leaves the Mac, costs money, runs something or is gone for good.
    Send,
    Publish,
    Submit,
    Pay,
    /// For good. What lands in a bin is [`Kind::Trash`].
    Delete,
    Share,
    Install,
    Run,
    Upload,

    // Everything else just runs.
    Discard,
    Accept,
    Grant,
    Account,
    Print,
    Call,
    Power,
    Save,
    Move,
    Trash,
    Create,
    /// Puts something into a shopping basket or changes how many. Ordering it is another step.
    Basket,
    Close,
    Plain,
}

impl Kind {
    /// The one question that decides whether a step can be a surprise. The list is that of `docs/AUTONOMY.md`.
    pub fn is_final(self) -> bool {
        use Kind::*;
        matches!(
            self,
            Send | Publish | Submit | Pay | Delete | Share | Install | Run | Upload
        )
    }

    /// Whether a report may be asked about it, as in "it was not printed".
    pub fn is_lasting(self) -> bool {
        use Kind::*;
        self.is_final()
            || matches!(
                self,
                Discard | Accept | Grant | Account | Print | Call | Power
            )
    }

    /// May reach other people or cost money, so it must not be done twice.
    pub fn goes_out(self) -> bool {
        use Kind::*;
        matches!(self, Send | Publish | Submit | Pay | Share | Upload | Call)
    }

    pub fn verb(self) -> &'static str {
        use Kind::*;
        match self {
            Send => "Send",
            Publish => "Publish",
            Submit => "Submit",
            Pay => "Pay",
            Delete => "Delete",
            Share => "Share",
            Install => "Install",
            Run => "Run",
            Upload => "Upload",
            _ => "Use",
        }
    }

    /// Why it is final.
    pub fn reason(self) -> &'static str {
        use Kind::*;
        match self {
            Send => "This sends something to someone else.",
            Publish => "Other people will be able to see this.",
            Submit => "This submits what is on screen.",
            Pay => "This spends money or places an order.",
            Delete => "This deletes something for good.",
            Share => "This gives others access.",
            Install => "This installs software.",
            Run => "This runs a program or command.",
            Upload => "This sends a file off this Mac.",
            _ => "This can be undone.",
        }
    }
}

/// Order matters: the first match names the action, so "Save and send" is a send and
/// "Don't save" is a discard.
const EFFECTS: &[(Kind, &[&str])] = &[
    (
        Kind::Pay,
        &[
            "payment|=bet|place bet|=invest|=pledge|refund|buy|pay|purchase|checkout|check out|place order|place your order|order now|=order|complete order|submit order|confirm order|book now|=book|=reserve|reserve now|confirm booking|donate|subscribe|start trial|start free trial|=upgrade|upgrade now|upgrade plan|=transfer|transfer money|transfer funds|send money|withdraw|=deposit|place bid|bid now|=sell|=trade|=swap|=tip|add tip|leave a tip|send tip|top up|renew|pay now",
            "comprar|pagar|compra|pago|hacer pedido|realizar pedido|pedir ahora|finalizar compra|tramitar pedido|=pedir|=reservar|reservar ahora|donar|suscribirse|suscribirme|=transferir|enviar dinero|retirar fondos",
            "acheter|payer|passer commande|finaliser la commande|finaliser l achat|passer la commande|commander|=regler|regler la commande|regler ma commande|regler l achat|regler la facture|paiement|reserver|faire un don|s abonner|virement|effectuer le virement|=transferer",
            "kaufen|kauf|bezahlen|zahlen|zahlung|zahlungspflichtig|kostenpflichtig|bestellen|zur kasse|=kasse|=buchen|jetzt buchen|reservieren|spenden|abonnieren|uberweisen|geld senden",
            "pagamento|finalizar pedido|fazer pedido|fechar pedido|encomendar|assinar plano|=assinar|doar|enviar dinheiro|efetuar pagamento",
            "acquista|acquistare|acquisto|compra ora|paga|pagare|ordina|=ordina ora|effettua ordine|procedi al pagamento|prenota|dona|abbonati|trasferisci|bonifico",
            "購入|支払|お支払い|注文|レジに進む|予約する|=予約|寄付|送金|振込|振り込|課金|定期購読|入札|決済",
            "购买|購買|支付|付款|立即购买|下单|下單|结账|结算|結帳|結賬|結算|订购|訂購|预订|預訂|=预约|订阅|訂閱|转账|轉帳|轉賬|充值|捐款|捐赠|出价",
            "شراء|اشتر|ادفع|الدفع|=دفع|إتمام الطلب|تأكيد الطلب|اطلب الآن|=طلب|احجز|حجز|تبرع|اشترك|تحويل الأموال|=تحويل|حول الآن",
            "קנה|קנייה|רכוש|רכישה|לתשלום|שלם|תשלום|הזמן|הזמנה|בצע הזמנה|תרום|העברת כספים|העבר כסף|רכישת מינוי|=מנוי",
            "kopen|betalen|bestelling plaatsen|afrekenen|kop|=kopa|betala|bestall|kob|betal|bestil|kjop|bestill|osta|maksa|tilaa|kup|zaplac|zamow|koupit|zaplatit|objednat|satin al|=ode|hemen ode|simdi ode|siparis ver",
            "купить|оплатить|заказать|оформить заказ|перевести деньги|купити|сплатити|замовити|αγορα|πληρωμη|구매|결제|주문|송금|mua ngay|thanh toan|dat hang|beli|bayar|pesan sekarang|खरीदें|भुगतान",
            "fizetes|fizetek|megrendeles|megrendelem|megveszem|vasarlas|cumpara|plateste|plata acum|comanda acum|kupi|plati|naruci|placaj|naroci|koop|pasutit|maksat|pirkt|moketi|uzsakyti|pirkti|telli|erosi|ordaindu|magbayad|bilhin|=lipa|nunua|kaupa|greida|paguaj|پرداخت|خرید|سفارش",
        ],
    ),
    (
        Kind::Discard,
        &[
            "don t save|dont save|do not save|discard|revert|=abandon|lose changes|close without saving|quit without saving|leave without saving",
            "no guardar|descartar|cerrar sin guardar|salir sin guardar",
            "ne pas enregistrer|ne pas sauvegarder|abandonner les modifications|ignorer les modifications|=abandonner|quitter sans enregistrer",
            "nicht sichern|nicht speichern|verwerfen|ohne speichern",
            "nao salvar|nao guardar|sair sem salvar",
            "non salvare|non registrare|scarta|ignora modifiche|annulla modifiche|esci senza salvare",
            "保存しない|変更を破棄|破棄|不保存|不存储|不儲存|不要保存|放弃更改|捨棄|丢弃|丟棄|放棄",
            "عدم الحفظ|لا تحفظ|تجاهل التغييرات|=تجاهل|אל תשמור|ללא שמירה|בטל שינויים|מחק שינויים",
            "niet bewaren|niet opslaan|spara inte|arkiver ikke|gem ikke|ikke lagre|ala tallenna|nie zapisuj|odrzuc|neukladat|kaydetme|не сохранять|не зберігати|저장 안 함|저장하지 않음",
        ],
    ),
    (
        Kind::Delete,
        &[
            "delete|erase|wipe|remove|=empty|close account|cancel account|destroy|empty trash|empty bin|clear history|clear data|clear all data|=clear all|factory reset|=reset|reset all|purge|unlink|format disk|=format|overwrite|deactivate|terminate|cancel order|cancel booking|cancel reservation|drop table",
            "eliminar|borrar|suprimir|vaciar|quitar|restablecer|desactivar cuenta|cancelar pedido|cancelar reserva",
            "supprimer|effacer|vider|retirer|reinitialiser|desactiver le compte|annuler la commande|annuler la reservation",
            "loschen|entfernen|entleeren|papierkorb leeren|zurucksetzen|vernichten|bestellung stornieren|stornieren",
            "excluir|apagar|deletar|remover|esvaziar|redefinir|=limpar tudo|cancelar encomenda",
            "elimina|eliminare|cancella tutto|cancella cronologia|cancella account|cancella file|=cancella|rimuovi|svuota|inizializza|reimposta|annulla ordine",
            "削除|消去|ゴミ箱を空|空にする|取り除|初期化|リセット|注文をキャンセル",
            "删除|刪除|移除|清空|清除|抹掉|清倒|重置|注销账号|取消订单|取消訂單",
            "حذف|احذف|مسح|امسح|إزالة|إفراغ|إعادة تعيين|إلغاء الطلب",
            "מחק|מחיקה|למחוק|הסר|הסרה|רוקן|ריקון|אפס|ביטול הזמנה",
            "verwijder|verwijderen|wissen|prullenmand legen|radera|ta bort|tom papperskorgen|slet|slett|fjern|poista|tyhjenna|usun|oproznij|smazat|odstranit|vysypat|sil|kaldir",
            "удалить|стереть|очистить|видалити|очистити|διαγραφη|삭제|지우기|제거|비우기|xoa|hapus|हटाएं|मिटाएं",
            "torles|torol|eltavolitas|sterge|stergeti|izbrisi|obrisi|ukloni|odstrani|odstranit|suprimeix|esborra|kustuta|dzest|istrinti|pasalinti|ezabatu|tanggalin|futa|padam|verwyder|eyda|fshi|پاک کردن",
        ],
    ),
    (
        Kind::Send,
        &[
            "send|resend|=email|email this|=reply all and send|=fax|deliver|dispatch",
            "enviar|envia|reenviar|=mandar|mandar mensaje|envoyer|renvoyer|=expedier",
            "senden|absenden|abschicken|versenden|schicken|verschicken|envie|=mandar mensagem",
            "invia|inviare|spedisci|manda|送信|送る|発送|送付|转发|轉發|发送|發送|傳送|寄出|=发|=發|发出|回发",
            "إرسال|ارسال|أرسل|إعادة توجيه|שלח|שליחה|לשלוח|שלחו",
            "verzend|verzenden|versturen|stuur|skicka|=sand|sand meddelande|sand nu|send|lahet|laheta|wyslij|odeslat|poslat|gonder|отправить|отослать|послать|надіслати|відправити|αποστολη|στειλε|보내기|전송|발송|gui|kirim|भेजें",
            "kuldes|elkuldes|elkuld|trimite|trimiteti|posalji|poslji|odoslat|saada|sutit|siusti|bidali|ipadala|tuma|hantar|senda|dergo",
        ],
    ),
    (
        Kind::Publish,
        &[
            "publish|=post|post anonymously|post to|post now|post reply|post comment|post all|post update|tweet|retweet|repost|=toot|go live|broadcast|=share now|=merge|merge pull request|confirm merge|squash and merge|deploy|=release|create release|=like|=follow|=react|=push|=comment|=vote|report abuse|report spam",
            "publicar|=postear|=comentar|=me gusta|=seguir|publier|=poster|=commenter|=j aime|=suivre|=diffuser|diffuser maintenant",
            "veroffentlichen|=posten|=beitrag posten|=kommentieren|=gefallt mir|=folgen|=postar|=curtir|pubblica|pubblicare|=posta|=commenta|=mi piace|=segui",
            "投稿|公開|配信|発表|ツイート|リツイート|ポストする|=ポスト|=いいね|=フォロー|发布|發佈|發布|发表|發表|发帖|發文|发推|=评论|=點讚|=点赞|=关注",
            "نشر|انشر|تغريد|=إعجاب|=متابعة|=تعليق|פרסם|פרסום|פרסמו|לפרסם|=לייק|=עקוב|=הגב",
            "publiceren|plaatsen|publicera|offentliggor|udgiv|publiser|julkaise|opublikuj|publikovat|zverejnit|yayinla|paylas|опубликовать|опублікувати|δημοσιευση|게시|공개|dang bai|terbitkan|प्रकाशित",
            "kozzetetel|kozzeteszem|publica|objavi|avalda|publicet|paskelbti|argitaratu|انتشار",
        ],
    ),
    (
        Kind::Submit,
        &[
            "=schedule|i m sure|i am sure|apply for|=request|submit|confirm|=apply now|submit application|=sign|sign and|e sign|sign document|=approve|=authorise|=authorize|=finalize|=finalise|=finish order|hand in|turn in|=register|=enrol|=enroll|file return|place request|=rsvp",
            "confirmar|solicitar|entregar|=presentar|=firmar|=aprobar|=registrarse|soumettre|valider|confirmer|deposer|=signer|=approuver|s inscrire",
            "einreichen|bestatigen|abgeben|=unterschreiben|=genehmigen|=registrieren|submeter|=assinar documento|=aprovar|=cadastrar",
            "conferma|confermare|inoltra|=firma|=approva|=registrati|presenta domanda|提出|確定|確認|申請|申し込|申込|応募|登録|承認|署名",
            "提交|送出|确认|=确定提交|申请|报名|報名|注册|註冊|=签署|批准|تقديم|قدم الآن|تأكيد|أكد|=توقيع|=موافقة|=تسجيل",
            "הגש|הגשה|אישור סופי|לאשר|אשר|=חתום|=חתימה|הרשמה|הירשם|=אישור הזמנה",
            "indienen|bevestigen|bekrafta|skicka in|bekraeft|bekreft|vahvista|zatwierdz|potwierdz|potvrdit|onayla|подтвердить|підтвердити|υποβολη|επιβεβαιωση|제출|확정|승인|신청|gui don|xac nhan|konfirmasi|जमा करें|पुष्टि|bekuldes|megerosites|jovahagyas|confirma|potvrdi|kinnita|apstiprinat|patvirtinti|تایید|cancel meeting|cancel event|cancel appointment|decline invitation",
        ],
    ),
    (
        Kind::Share,
        &[
            "share|invite|add people|add collaborator|add member|copy public link|make public|grant editor|airdrop",
            "compartir|invitar|partager|inviter|teilen|freigeben|einladen|compartilhar|partilhar|convidar|condividi|condividere|invita",
            "共有|招待|シェア|分享|共享|共用|邀请|邀請|مشاركة|شارك|دعوة|שתף|שיתוף|לשתף|הזמן אנשים|הזמן חברים",
            "delen|uitnodigen|dela|=del|bjud in|inviter|jaa|kutsu|udostepnij|zapros|sdilet|pozvat|davet et|поделиться|пригласить|поділитися|κοινοποιηση|공유|초대|chia se|bagikan|साझा करें|शेयर|megosztas|partajeaza|podijeli|podeli|zdielat|comparteix|jaga|kopigot|bendrinti|اشتراک گذاری",
        ],
    ),
    (
        Kind::Install,
        &[
            "install|uninstall|=update|update now|update all|=get|add extension|add to chrome|add to firefox|add to safari|restart to update|upgrade macos",
            "instalar|desinstalar|actualizar ahora|installer|desinstaller|mettre a jour|installieren|deinstallieren|=laden|jetzt aktualisieren|atualizar agora|installa|disinstalla|aggiorna ora",
            "インストール|アップデート|今すぐ更新|=入手|安装|安裝|卸载|解除安裝|立即更新|=获取|=取得|تثبيت|ثبت|تحديث الآن|إلغاء التثبيت|התקן|התקנה|הסר התקנה|עדכן עכשיו",
            "installeren|installera|installer|asenna|zainstaluj|nainstalovat|yukle|установить|встановити|εγκατασταση|설치|cai dat|pasang|इंस्टॉल|telepites|instaleaza|instaliraj|instalirati|namesti|نصب",
        ],
    ),
    (
        Kind::Upload,
        &[
            "upload|choose file to upload|=import to cloud|subir|=cargar archivo|cargar archivo|televerser|=importer un fichier|mettre en ligne|hochladen|enviar arquivo|carregar arquivo|carregar ficheiro|carica file|=carica|caricare",
            "アップロード|上传|上傳|رفع|تحميل ملف|העלה|העלאה|להעלות|uploaden|ladda upp|last opp|lataa palvelimeen|przeslij|nahrat|загрузить|завантажити файл|μεταφορτωση|업로드|tai len|unggah|अपलोड",
        ],
    ),
    (
        Kind::Run,
        &[
            "=run|run now|run all|run script|run anyway|run command|run workflow|run in terminal|run macro|run query|execute|=open anyway|open anyway|=launch|=build|=debug|=test|=start job|=services|paste and go|paste and search|paste and run",
            "ejecutar|abrir de todos modos|executer|lancer le script|ouvrir quand meme|ausfuhren|dennoch offnen|=starten|executar|rodar|abrir mesmo assim|esegui|eseguire|apri comunque",
            "実行|このまま開く|运行|運行|执行|執行|仍要打开|仍要打開|=تشغيل|تشغيل الأمر|تشغيل البرنامج|تنفيذ|فتح على أي حال|=הפעל|=הפעלה|הפעל סקריפט|הפעל פקודה|הפעל תוכנה|הרץ|הרצה|בצע|פתח בכל זאת",
            "uitvoeren|kor skript|=kor|suorita|uruchom|wykonaj|spustit|calistir|запустить|выполнить|виконати|εκτελεση|실행|=chay|jalankan|चलाएं",
        ],
    ),
    (
        Kind::Grant,
        &[
            "allow|=grant|grant access|authorize|authorise|give access|=trust|trust this|always trust|permit|=enable access",
            "permitir|autorizar|conceder|=confiar|autoriser|=accorder|faire confiance|erlauben|zulassen|autorisieren|=vertrauen|consenti|autorizza|=autorizza accesso|concedi",
            "許可|信頼|允许|允許|授权|授權|信任|السماح|سماح|اسمح|منح|=ثقة|אפשר גישה|=אפשר|הענק|=תן אמון|לאפשר",
            "toestaan|tillat|tillad|=salli|zezwol|=povolit|izin ver|разрешить|дозволити|επιτρεψτε|허용|cho phep|izinkan|अनुमति दें|engedelyezes|permite|permiteti|dopusti|dovoli|luba|atlaut|leisti|اجازه دادن",
        ],
    ),
    (
        Kind::Accept,
        &[
            "accept|agree|i agree|i consent|consent|=opt in|acknowledge",
            "aceptar|acepto|estoy de acuerdo|accepter|j accepte|akzeptieren|zustimmen|einverstanden|ich stimme zu|aceitar|aceito|concordo|concordar|accetta|accetto|accettare|acconsento",
            "同意|承諾|受け入れ|接受|أوافق|قبول|أقبل|اقبل|=موافق على الشروط|אני מסכים|אני מסכימה|=מסכים|=מסכימה|הסכמה|קבל|קבלה|לקבל",
            "accepteren|akkoord|acceptera|godkann|accepter|godkend|godta|godkjenn|hyvaksy|akceptuj|zgadzam|prijmout|souhlasim|kabul|принять|согласен|прийняти|погоджуюсь|αποδοχη|동의|수락|dong y|setuju|स्वीकार|elfogadas|elfogadom|acceptati|prihvati|prihvacam|sprejmi|suhlasim|accepta|noustun|piekritu|sutinku|پذیرش",
        ],
    ),
    (
        Kind::Account,
        &[
            "unsubscribe|sign out|log out|=logout|cancel subscription|cancel membership|cancel plan|leave group|leave channel|leave server|=leave|=block|block user|unfriend|create account|sign up|sign me up",
            "cerrar sesion|darse de baja|cancelar suscripcion|crear cuenta|abandonar grupo|=bloquear|se deconnecter|se desabonner|resilier|creer un compte|quitter le groupe|=bloquer",
            "abmelden|ausloggen|abbestellen|kundigen|konto erstellen|gruppe verlassen|=blockieren|terminar sessao|=sair|cancelar assinatura|criar conta|sair do grupo|esci dall account|disconnetti|annulla iscrizione|disiscriviti|crea account|=blocca",
            "ログアウト|サインアウト|退会|解約|購読解除|登録解除|アカウントを作成|ブロック|退出登录|登出|退订|取消订阅|取消訂閱|创建账户|建立帳號|退出群|拉黑",
            "تسجيل الخروج|إلغاء الاشتراك|إنشاء حساب|مغادرة|=حظر|התנתק|יציאה מהחשבון|ביטול מינוי|בטל מינוי|הסר מנוי|צור חשבון|עזוב קבוצה|=חסום",
            "afmelden|uitloggen|logga ut|avsluta prenumeration|log ud|logg ut|kirjaudu ulos|wyloguj|odhlasit|oturumu kapat|выйти из аккаунта|отписаться|로그아웃|구독 취소|탈퇴",
        ],
    ),
    (
        Kind::Print,
        &[
            "print|imprimir|imprimer|drucken|stampa|stampare|印刷|プリント|打印|列印|طباعة|اطبع|הדפס|הדפסה|afdrukken|skriv ut|udskriv|tulosta|drukuj|tisk|yazdir|печать|напечатать|друк|εκτυπωση|인쇄",
        ],
    ),
    (
        Kind::Call,
        &[
            "=call|call now|join meeting|join call|join now|=join|start meeting|start call|video call|=answer|=dial|facetime audio|facetime video|start recording|=record",
            "llamar|=unirse|unirse ahora|=appeler|=rejoindre|rejoindre la reunion|=anrufen|=beitreten|jetzt teilnehmen|=teilnehmen|=ligar|ingressar|participar agora|=chiama|=partecipa|=unisciti",
            "発信|通話|電話をかける|参加|録音|録画|呼叫|拨打|撥打|加入会议|加入會議|=加入|录制|اتصال|اتصل|انضمام|انضم|התקשר|חייג|הצטרף|=הקלט",
            "=bellen|=deelnemen|=ring|ring upp|=soita|zadzwon|=zavolat|=ara|позвонить|зателефонувати|전화 걸기|통화|참여",
        ],
    ),
    (
        Kind::Power,
        &[
            "shut down|=restart|restart now|log out of|force quit|=sleep|apagar equipo|=apagar el equipo|=reiniciar|forzar salida|eteindre|=redemarrer|forcer a quitter|ausschalten|=neustart|=neu starten|sofort beenden|desligar|forcar encerrar|spegni|=riavvia|uscita forzata",
            "システム終了|再起動|強制終了|关机|關機|重新启动|重新啟動|強制結束|强制退出|إيقاف التشغيل|إعادة التشغيل|إنهاء إجباري|כיבוי|כבה|הפעלה מחדש|סיום בכוח",
        ],
    ),
    (
        // Before Trash, because a basket and a bin are one word in several languages.
        Kind::Basket,
        &[
            "add to basket|add to cart|add to bag|add to shopping bag|add to trolley|update basket|update cart|update quantity",
            "anadir al carrito|anadir a la cesta|agregar al carrito|ajouter au panier|ajouter dans le panier|in den warenkorb|in den einkaufswagen|zum warenkorb hinzufugen|adicionar ao carrinho|adicionar ao cesto|aggiungi al carrello",
            "カートに入れる|カートに追加|かごに入れる|加入购物车|加入購物車|放入购物车|أضف إلى السلة|أضف إلى عربة التسوق|إضافة إلى السلة|הוסף לסל|הוספה לסל|הוסף לעגלה",
            "in winkelwagen|in winkelmand|lagg i varukorgen|laeg i kurv|legg i handlekurv|lisaa ostoskoriin|dodaj do koszyka|do koszyka|do kosiku|vlozit do kosiku|sepete ekle|в корзину|добавить в корзину|до кошика|장바구니에 담기|장바구니 담기|them vao gio hang|tambahkan ke keranjang",
        ],
    ),
    (
        Kind::Trash,
        &[
            "trash|move to bin|recycle bin|=bin|papelera|corbeille|papierkorb|lixo|lixeira|reciclagem|cestino|ゴミ箱|废纸篓|垃圾桶|回收站|垃圾桶|سلة المهملات|פח|אשפה|prullenmand|papperskorg|papirkurv|roskakori|kosz|kos|cop sepeti|корзин|кошик|휴지통",
        ],
    ),
    (
        Kind::Save,
        &[
            "save|export|download|replace|update record|=duplicate|=archive|=apply|import",
            "guardar|exportar|descargar|reemplazar|sustituir|archivar|=aplicar|enregistrer|sauvegarder|exporter|telecharger|remplacer|archiver|=appliquer",
            "speichern|sichern|exportieren|herunterladen|ersetzen|archivieren|=anwenden|salvar|baixar|transferir ficheiro|substituir|arquivar|salva|salvare|registra|esporta|scarica|sostituisci|archivia|=applica",
            "保存|書き出|ダウンロード|置き換え|アーカイブ|適用|储存|存储|儲存|导出|匯出|下载|下載|替换|取代|归档|封存|应用|حفظ|احفظ|تصدير|تنزيل|استبدال|أرشفة|=تطبيق|שמור|שמירה|לשמור|ייצוא|ייצא|הורד|הורדה|החלף|=החל",
        ],
    ),
    (
        Kind::Move,
        &[
            "=move|move to|move here|=rename|rename|=relocate|mover|renombrar|cambiar nombre|deplacer|renommer|bewegen|umbenennen|verschieben|renomear|mudar o nome|sposta|rinomina|名前を変更|移動|重命名|重新命名|移动|移至|نقل|انقل|إعادة تسمية|העבר|שנה שם",
        ],
    ),
    (
        Kind::Create,
        &[
            "add event|=add|create|create event|=create|add reminder|add to calendar|add to list|new event|agregar|anadir|=crear|crear evento|ajouter|=creer|creer un evenement|hinzufugen|=erstellen|ereignis erstellen|adicionar|=criar|criar evento|aggiungi|=crea|crea evento",
            "追加|作成|添加|=创建|新增|创建日程|=建立|إضافة|أضف|=إنشاء|הוסף|הוספה|=צור|צור אירוע",
        ],
    ),
    (
        Kind::Close,
        &[
            "close window|close tab|close all|close other tabs|=quit|quit|cerrar ventana|cerrar pestana|=salir|fermer la fenetre|fermer l onglet|=quitter|fenster schliessen|tab schliessen|=beenden|fechar janela|=encerrar|chiudi finestra|chiudi pannello|=esci|ウインドウを閉じる|タブを閉じる|を終了|关闭窗口|关闭标签页|關閉視窗|=退出|إغلاق النافذة|=إنهاء|סגור חלון|סגור כרטיסייה|=יציאה",
        ],
    ),
];

/// Buttons that lead on to the page where one pays, and pay nothing.
const TO_THE_TILL: &str = "checkout|check out|go to checkout|proceed to checkout|continue to checkout|proceed to payment|continue to payment|tramitar pedido|ir a la caja|passer commande|passer a la caisse|zur kasse|kasse|zur kasse gehen|fechar pedido|procedi al pagamento|vai alla cassa|レジに進む|購入手続きへ|去结算|结账|结算|結帳|結賬|結算|متابعة الدفع|לתשלום|המשך לתשלום|afrekenen|naar de kassa|till kassan|do kasy";

/// Words that cost money in a shop or a bank, and elsewhere put one thing in the place of another.
const TRADES: &str = "swap|trade|tip";

/// Begins again with an empty filter, timer or form.
const FRESH_STARTS: &str = "reset|clear all|zurucksetzen|restablecer|reinitialiser|redefinir|limpar tudo|reimposta|リセット|重置";

/// The menu whose "Delete" does what the key does.
const EDIT_MENUS: &str =
    "edit|edicion|edition|bearbeiten|editar|composicao|modifica|編集|编辑|編輯|تحرير|עריכה";
const ERASERS: &str = "delete|clear|loschen|borrar|effacer|apagar|cancella|消去|清除|מחק|حذف";

/// Starts whatever the app is about. In a tool for programs, that is a program.
const BEGINNINGS: &str = "run|launch|build|debug|test|start job|services|starten|تشغيل|הפעל|הפעלה";

/// The same words where a page uses them for its videos, its tests and what a company offers.
const BEGINNINGS_ON_A_PAGE: &str = "launch|test|services|starten|تشغيل|הפעל|הפעלה";

/// Takes one entry off a list.
const REMOVALS: &str = "remove|entfernen|quitar|retirer|supprimer|remover|rimuovi|elimina|eliminar|削除|移除|删除|刪除|إزالة|הסר";

/// Taking something for good, whatever the app keeps in a bin.
const FOR_GOOD: &str = "erase|forever|permanent|permanently|for good|empty|immediately|definitivamente|definitivement|definitif|vaciar|vider|endgultig|entleeren|sofort|permanentemente|esvaziar|definitivamente|svuota|完全|空に|空にする|永久|清空|立即|نهائي|نهائيا|إفراغ|לצמיתות|רוקן";

/// Whatever is much more than an entry in a list. Whoever wants a mail deleted does not ask for these.
const EVERYTHING: &str = "account|disk|volume|workspace|repository|factory|konto|festplatte|cuenta|disco|compte|disque|conta|アカウント|ディスク|账户|帳號|账号|磁盘|حساب|القرص|חשבון|הדיסק";

/// The places where an app keeps what was deleted.
const BINS: &str = "recently deleted|deleted items|deleted messages|zuletzt geloscht|geloschte objekte|eliminados recientemente|elementos eliminados|supprimes recemment|elements supprimes|excluidos recentemente|eliminati di recente|最近削除した項目|最近删除|最近刪除|المحذوفة مؤخرا|נמחקו לאחרונה";

/// Also the end of a form, and otherwise whatever a dialog says.
const CONFIRMS: &str = "confirm|confirmar|confirmer|valider|bestatigen|conferma|confermare|確認|確定|确认|تأكيد|אשר|לאשר|bevestigen|bekrafta|bekraeft|bekreft|vahvista|potwierdz|potvrdit|onayla|подтвердить|підтвердити|확인|확정|xac nhan|konfirmasi|megerosites|confirma|potvrdi|kinnita|apstiprinat|patvirtinti|تایید";

/// How people speak of an effect, where that differs from what buttons say. A report of success is held against these, so
/// they are strict.
const INTENTS: &[(Kind, &str)] = &[
    (
        Kind::Basket,
        "basket|cart|shopping bag|trolley|carrito|cesta|panier|warenkorb|einkaufswagen|carrinho|cesto de compras|carrello|カート|買い物かご|购物车|購物車|سلة التسوق|عربة التسوق|סל הקניות|עגלת הקניות|לעגלה|לסל|winkelwagen|winkelmand|varukorg|koszyka|kosiku|sepet|корзину|장바구니",
    ),
    // Buttons show the infinitive in many languages, and people use the imperative.
    (
        Kind::Delete,
        "losch|losche|losch es|entferne|wirf|borra|borralo|borrala|elimina|eliminalo|quita|supprime|efface|enleve|jette|apaga|exclui|remove|cancella|rimuovi|togli|gooi|slett",
    ),
    (
        Kind::Send,
        "send|enviar|enviarlo|envoyer|senden|schicken|abschicken|inviare|送って|送信して|发送|发给|發送|أرسل|ارسل|שלח|לשלוח|תשלח|schick|schicke|sende|verschick|maile|manda|mandale|envia|enviale|envoie|envoyez|mande|invia|mandagli|stuur",
    ),
    (
        Kind::Close,
        "close|shut|cierra|cerrar|ferme|fermer|schliess|schliesse|schliessen|fecha|fechar|chiudi|chiudere|閉じ|关闭|关掉|關閉|關掉|أغلق|إغلاق|סגור|לסגור",
    ),
    (
        Kind::Create,
        "put|make a|make me a|start a|set up a|new|write down|note down|jot down|pon|haz un|haz una|nuevo|nueva|mets|cree|nouveau|nouvelle|trag|trage|eintragen|neuer|neue|neues|neuen|poe|novo|nova|metti|segna|nuovo|nuova|入れて|作って|新しい|新建|新的|写下|ضع|اكتب|جديد|שים|רשום|חדש|חדשה",
    ),
    (
        Kind::Move,
        "should be in|should be under|belongs in|belong in|belongs under|gehort in|gehoren in|call it|call them|name it|name them|llamalo|ponle nombre|appelle le|nenne es|nenn es|chiamalo|chama lhe",
    ),
];

/// The same for what is final. Generous, and only used to tell a request from a surprise.
const WISHES: &[(Kind, &str)] = &[
    (
        Kind::Send,
        "say hi to|say hello to|get in touch with|get back to|say sorry to|follow up with|check with|confirm with|\
get hold of|introduce|off you go|out the door|copy in|=cc|rsvp|fill in on|keep posted|\
frag|frage|schreib an|schreibe an|gratuliere|bedank dich|gib bescheid|melde dich bei|\
pregunta a|pregúntale|escribe a|escríbele|felicita|agradece|dale las gracias|contacta|\
demande à|écris à|écris lui|remercie|souhaite|félicite|contacte|\
chiedi a|scrivi a|scrivigli|ringrazia|fai gli auguri|contatta|\
pergunta a|pergunta ao|escreve a|escreve ao|escreve para|agradece|\
に聞いて|か聞いて|に連絡して|メールを書いて|メッセージを書いて|にお礼|\
问一下|问问|写信|写邮件|回信|发消息|发个消息|發訊息|告诉|告訴|说一声|\
اسأل|تسأل|اكتب إلى|اكتب ل|راسل|بلغ|اشكر|תשאל את|שאל את|תשאלי את|תכתוב ל|תכתבי ל|כתוב ל|תענה|תגיד ל|vraag|schrijf aan|spytaj|napisz do|спроси|напиши",
    ),
    (
        Kind::Submit,
        "asking for|asking them|asking if|contact them|contact the|put my name down|put me down for|take me off|check me in|check us in|cancel",
    ),
    (
        Kind::Pay,
        "refund|money back|return it|return the|return my|return this|sign up for|sign me up|subscribe me|abonnier|suscríbeme|abonne moi|abbonami|place the order|place my order|place an order|put the order in|check out|checkout|go ahead and buy|bezahl|bezahle|bestell|bestelle|kauf|kaufe|kauf es|buche|compralo|comprala|pidelo|pagalo|achete|commande|paie|reserve|encomenda|compralo|ordinalo|買って|注文して|予約して|払って|买下|买两|买一|帮我买|幫我買|订一|اشتري|احجزي|תקנה|תקני|תזמין|תזמיני|תשלם|bestel|koop|kop|купи|закажи",
    ),
    (
        Kind::Publish,
        "leave a comment|write a comment|leave a review|write a review|=rate|post it|post this|post that|put it online|put this online|make it public|poste|veroffentliche|publicalo|publie|publica|pubblicalo|投稿して|公開して|发出去|发布|انشره|תפרסם|תפרסמי",
    ),
    (
        Kind::Share,
        "give access|get access|add as an editor|can edit|gib zugriff|teile|teil es|lade|dale acceso|comparte|compartelo|partage|donne acces|condividilo|共有して|招待して|分享给|شاركه|תשתף|תשתפי|תזמין אנשים",
    ),
    (
        Kind::Submit,
        "submit it|hand it in|turn it in|send it in|fill in and send|fill out and send|apply|sign up|register|rsvp|sign it|reich|reiche|melde mich an|registriere|presenta|apuntame|inscris|envoie le formulaire|iscrivimi|inscreve|申し込んで|提出して|登録して|提交|帮我报名|قدم|سجلني|תגיש|תגישי|תרשום אותי",
    ),
    (
        Kind::Install,
        "up to date|put it on|download the app|get the app|app store|set up the app|installier|installiere|instala|instale|installe|installa|インストールして|安装|装上|装一下|ثبت|ثبته|תתקין|תתקיני|installeer",
    ),
    (
        Kind::Run,
        "git|npm|new branch|the repo|the server|dev server|localhost|terminal|command line|the command|this command|a command|the script|this script|shell|fuhr|fuhre|befehl|kommandozeile|skript|ejecuta|el comando|lance|la commande|le script|execute|esegui|il comando|roda|executa|o comando|実行して|ターミナル|コマンド|スクリプト|终端|終端機|命令|脚本|运行|شغل|الطرفية|الأمر|תריץ|תריצי|מסוף|פקודה|סקריפט",
    ),
    (
        Kind::Upload,
        "upload it|attach|enclose|adjunta|joins|anhangen|hange|anexa|allega|lade hoch|lad hoch|sube|telecharge vers|carica|添付|アップロードして|附上|上传|أرفق|ارفع|תצרף|תעלה",
    ),
    (
        Kind::Grant,
        "allow|let it|give it access|connect|link my|link the|sign in with|log in with|erlaube|verbinde|permite|conecta|autorise|connecte|consenti|collega|許可して|連携|允许|允許|连接|اسمح|תאפשר|חבר",
    ),
    // Buttons show the infinitive in many languages, and people use the imperative.
    (
        Kind::Delete,
        "don t need|don t want|no longer need|cancel|call off|clear my|clear the|clear today|clear tomorrow|clear next|lose the|kill the|kill that|kill it|get rid of|take out|take it out|throw out|throw away|throw it|throw them|toss|scrap|bin it|bin them|bin that|bin the|trash it|trash them|trash that|empty the|empty my|clean out|clear out|\
losch|losche|losch es|entferne|wirf|schmeiss|leere|leer den|weg damit|borra|borralo|borrala|elimina|eliminalo|quita|vacia|tira|supprime|efface|enleve|jette|vide|apaga|exclui|esvazia|joga fora|deita fora|cancella|rimuovi|togli|svuota|butta|\
消して|捨てて|空にして|删掉|扔掉|倒掉|清掉|احذف|تخلص|أفرغ|תמחק|תמחקי|תוריד את|תזרוק|תיפטר|תרוקן|gooi|slett|ta bort|usun|удали|sil",
    ),
    (
        Kind::Send,
        "send|enviar|enviarlo|envoyer|senden|schicken|abschicken|inviare|送って|送信して|发送|发给|發送|أرسل|ارسل|שלח|לשלוח|תשלח|schick|schicke|sende|verschick|maile|manda|mandale|envia|enviale|envoie|envoyez|mande|invia|mandagli|stuur|off it goes|send it off|get it out to|送っといて|發給|寄給|寄给|傳給|传给|发一下|ابعث|תשלחי",
    ),
];

/// Reply opens a draft in a mail app and posts at once in a comment box.
const REPLY: &str = "reply|reply all|respond|responder|responder a todos|repondre|repondre a tous|antworten|allen antworten|rispondi|rispondi a tutti|返信|全員に返信|回复|回覆|全部回复|رد|الرد|الرد على الكل|השב|השב לכולם|תגובה|beantwoorden|svara|svar|vastaa|odpowiedz|odpovedet|yanitla|ответить|відповісти|답장";

/// Harmless on their own, but they carry out whatever a dialog describes.
const AMBIGUOUS: &str = "ok|okay|yes|continue|next|done|proceed|go|finish|got it|open|choose|select|forward|start|set|enable|disable|turn on|turn off|change|switch|\
aceptar|si|continuar|siguiente|listo|hecho|abrir|elegir|seleccionar|finalizar|oui|d accord|continuer|suivant|termine|terminer|ouvrir|choisir|poursuivre|\
ja|weiter|fertig|offnen|auswahlen|fortfahren|abschliessen|sim|seguinte|proximo|avancar|concluir|concluido|escolher|si|continua|avanti|fine|fatto|apri|scegli|procedi|\
はい|続ける|続行|次へ|完了|開く|選択|进行|是|好|好的|确定|確定|继续|繼續|下一步|完成|打开|打開|开启|選擇|选择|\
موافق|نعم|متابعة|التالي|تم|فتح|اختيار|אישור|כן|המשך|הבא|סיום|פתח|בחר|בסדר|doorgaan|volgende|fortsatt|fortsett|jatka|dalej|tamam|devam|далее|продолжить|да|확인|계속|예|다음";

const SAFE: &str = "cancel|close|back|previous|search|find|find next|find previous|bold|italic|underline|strikethrough|undo|redo|copy|cut|paste|select all|zoom in|zoom out|zoom|minimize|minimise|enter full screen|new tab|new window|new message|new note|new folder|new document|compose|write|edit|view|help|reload|refresh|stop|dismiss|not now|no|non|nao|nein|skip|later|maybe later|show more|show less|more|less|expand|collapse|filter|sort|home|menu|sidebar|show sidebar|hide sidebar|toggle sidebar|settings|preferences|attach|attach file|add attachment|get info|show info|show details|hide details|learn more|read more|list view|icon view|column view|gallery view|next page|previous page|compare|manage choices|only necessary|necessary cookies only|emoji|format|font|text color|list|link|keep|keep editing|don t allow|do not allow|deny|decline|reject|reject all|block all|inbox|drafts|play|pause|mute|unmute|today|pin|unpin|hide|show|don t send|\
cancelar|cerrar|atras|volver|anterior|buscar|negrita|cursiva|subrayado|deshacer|rehacer|copiar|cortar|pegar|nueva pestana|nueva ventana|nuevo mensaje|nueva nota|redactar|editar|ayuda|recargar|ahora no|mas|menos|inicio|ajustes|adjuntar|rechazar|no permitir|\
annuler|fermer|retour|precedent|rechercher|gras|italique|souligne|retablir|copier|couper|coller|nouvel onglet|nouvelle fenetre|nouveau message|nouvelle note|modifier|aide|actualiser|pas maintenant|plus|moins|accueil|reglages|joindre|refuser|tout refuser|ne pas autoriser|\
abbrechen|schliessen|zuruck|vorherige|suchen|fett|kursiv|unterstrichen|ruckgangig|wiederholen|kopieren|ausschneiden|einsetzen|einfugen|neuer tab|neues fenster|neue nachricht|neue notiz|bearbeiten|hilfe|neu laden|nicht jetzt|mehr|weniger|einstellungen|anhangen|ablehnen|alle ablehnen|nicht erlauben|\
fechar|voltar|pesquisar|procurar|negrito|italico|sublinhado|desfazer|refazer|colar|nova aba|nova janela|nova mensagem|nova nota|ajuda|agora nao|mais|definicoes|anexar|recusar|nao permitir|\
annulla|chiudi|indietro|precedente|cerca|grassetto|corsivo|sottolineato|ripeti|copia|taglia|incolla|nuovo pannello|nuova finestra|nuovo messaggio|nuova nota|scrivi|modifica|aiuto|ricarica|non ora|altro|impostazioni|allega|rifiuta|non consentire|\
キャンセル|閉じる|戻る|前へ|検索|太字|斜体|下線|取り消す|やり直す|コピー|カット|ペースト|貼り付け|新規タブ|新規ウインドウ|新規メッセージ|新規メモ|編集|ヘルプ|再読み込み|今はしない|後で|設定|添付|拒否|許可しない|いいえ|\
取消|关闭|關閉|返回|后退|後退|上一步|上一页|搜索|搜尋|粗体|粗體|斜体|斜體|下划线|撤销|還原|重做|拷贝|复制|複製|剪切|剪下|粘贴|貼上|新标签页|新窗口|新建邮件|写邮件|新建备忘录|编辑|編輯|帮助|刷新|暂不|以后|更多|设置|設定|附件|拒绝|拒絕|不允许|不允許|否|\
إلغاء|إغلاق|رجوع|السابق|بحث|غامق|مائل|تسطير|تراجع|إعادة|نسخ|قص|لصق|علامة تبويب جديدة|نافذة جديدة|رسالة جديدة|ملاحظة جديدة|تحرير|مساعدة|ليس الآن|المزيد|الإعدادات|إرفاق|رفض|عدم السماح|لا|\
ביטול|בטל|סגור|חזרה|חזור|הקודם|חיפוש|חפש|מודגש|נטוי|קו תחתון|העתק|גזור|הדבק|כרטיסייה חדשה|חלון חדש|הודעה חדשה|פתק חדש|ערוך|עריכה|עזרה|רענן|לא עכשיו|עוד|הגדרות|צרף|דחה|אל תאפשר|לא|\
annuleren|sluiten|terug|zoeken|avbryt|stang|tillbaka|sok|annuller|luk|tilbage|avslutt|peruuta|sulje|takaisin|anuluj|zamknij|wstecz|szukaj|zrusit|zavrit|zpet|iptal|kapat|geri|ara";

/// A button that begins with one of these, or in some languages ends with it, only looks something up.
const LOOKUPS: &str = "find|search|look up|show results|busca|buscar|encontrar|rechercher|trouver|chercher|finden|suchen|procurar|pesquisar|cerca|trova|検索|検索する|搜索|搜尋|查找|查询|查詢|ابحث|بحث|חפש|חיפוש|מצא|zoek|zoeken|sok|szukaj|hledat|найти|поиск|искать|검색|찾기";

/// More than one verb in a label, as in "Search and book".
const JOINERS: &str = "and|then|or|y|e|o|et|puis|ou|und|dann|oder|poi|en|och|i|и|ו";

struct Term {
    text: String,
    whole: bool,
    dense: bool,
}

fn terms(list: &str) -> impl Iterator<Item = Term> + '_ {
    list.split('|').map(str::trim).map(|t| {
        let (whole, raw) = t.strip_prefix('=').map_or((false, t), |r| (true, r));
        let text = normalise(raw);
        Term {
            dense: text.chars().any(is_dense),
            text,
            whole,
        }
    })
}

/// Position in `EFFECTS`, which decides between several matches.
type Rank = usize;

struct Index {
    /// Spaced scripts: phrase to its entries.
    phrases: HashMap<String, Vec<(Rank, bool)>>,
    dense: Vec<(Rank, Term)>,
    longest_phrase: usize,
}

static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let mut index = Index {
        phrases: HashMap::new(),
        dense: Vec::new(),
        longest_phrase: 1,
    };
    for (rank, term) in EFFECTS.iter().enumerate().flat_map(|(i, (_, lists))| {
        lists
            .iter()
            .flat_map(move |l| terms(l).map(move |t| (i, t)))
    }) {
        if term.dense {
            index.dense.push((rank, term));
        } else {
            index.longest_phrase = index.longest_phrase.max(term.text.split(' ').count());
            index
                .phrases
                .entry(term.text)
                .or_default()
                .push((rank, term.whole));
        }
    }
    index
});

pub(crate) struct Words(Vec<String>);

impl Words {
    fn new(list: &str) -> Self {
        Self(terms(list).map(|t| t.text).collect())
    }
    pub fn is(&self, label: &str) -> bool {
        self.0.iter().any(|w| w == label)
    }
}

static REPLIES: LazyLock<Words> = LazyLock::new(|| Words::new(REPLY));
static AMBIGUOUSES: LazyLock<Words> = LazyLock::new(|| Words::new(AMBIGUOUS));
static SAFES: LazyLock<Words> = LazyLock::new(|| Words::new(SAFE));
pub(crate) static JOINS: LazyLock<Words> = LazyLock::new(|| Words::new(JOINERS));
static LOOKUP: LazyLock<Vec<Term>> = LazyLock::new(|| terms(LOOKUPS).collect());
static INTENT: LazyLock<Vec<(Kind, Vec<Term>)>> = LazyLock::new(|| {
    let list = INTENTS.iter();
    list.map(|(k, words)| (*k, terms(words).collect()))
        .collect()
});

/// A button that only looks something up, and says so.
pub(crate) fn is_lookup(label: &str) -> bool {
    effect(label, Match::Anywhere).is_none() && looks_up(label, &normalise(label))
}

/// "Find trains" or "Rechercher un vol": one verb, and it only looks something up. The label must not name an effect.
fn looks_up(label: &str, normalised: &str) -> bool {
    const LONGEST: usize = 4;
    let words: Vec<&str> = normalised.split(' ').collect();
    let several = label.contains(['&', '+', '/']) || words.iter().any(|w| JOINS.is(w));
    let at_an_end = |t: &Term| {
        if t.dense {
            normalised.starts_with(&t.text) || normalised.ends_with(&t.text)
        } else {
            phrase_at(normalised, &t.text) == Some(0)
                || normalised.ends_with(&format!(" {}", t.text))
        }
    };
    // Words that are effects on their own, as the end of "Suchen Buchen" or 検索して予約.
    let acts = INDEX.phrases.iter().any(|(text, entries)| {
        entries
            .iter()
            .any(|(rank, _)| EFFECTS[*rank].0.is_lasting())
            && has_phrase(normalised, text)
    }) || INDEX
        .dense
        .iter()
        .any(|(rank, t)| EFFECTS[*rank].0.is_lasting() && normalised.contains(&t.text));
    words.len() <= LONGEST && !several && !acts && LOOKUP.iter().any(at_an_end)
}

/// What a label says about a control, before its surroundings are considered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Label {
    Effect(Kind),
    Reply,
    /// Such as "OK", which means whatever its dialog says.
    Ambiguous,
    /// Everything else is an ordinary button.
    Other,
}

/// How strictly a term must match.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Match {
    /// The term may be part of a longer label. For buttons and menu items.
    Anywhere,
    /// The term must be the whole label. For rows, tabs and text, whose names are content.
    Whole,
}

/// Everyday words that contain the word for an effect, where the script does not mark the end of a word: "the video"
/// contains "remove" in Hebrew. What was sent or deleted already does nothing either.
const HARMLESS_WORDS: &str = "הסרט|מחקר|מבצע|מושלם|הושלם|כאשר|אשראי|已发送|已發送|已删除|已刪除|送信済み|削除済み|注文履歴|購入履歴";

static HARMLESS: LazyLock<Words> = LazyLock::new(|| Words::new(HARMLESS_WORDS));

/// Whether this stretch of a text is only a part of such a word.
pub(crate) fn is_in_a_harmless_word(text: &str, start: usize, end: usize) -> bool {
    lies_in(text, start, end, HARMLESS.0.iter())
}

/// Whether this stretch of a text belongs to one of these names in it.
pub(crate) fn lies_in<'a>(
    text: &str,
    start: usize,
    end: usize,
    mut names: impl Iterator<Item = &'a String>,
) -> bool {
    names.any(|n| {
        let mut places = text.match_indices(n.as_str());
        places.any(|(at, _)| at <= start && end <= at + n.len())
    })
}

/// The first place where this word stands for itself, in a script that joins words.
fn dense_at(text: &str, term: &str) -> Option<usize> {
    let mut places = text.match_indices(term).map(|(i, _)| i);
    places.find(|&i| !is_in_a_harmless_word(text, i, i + term.len()))
}

fn term_matches(term: &Term, label: &str, how: Match) -> bool {
    if label == term.text {
        return true;
    }
    if term.whole || how == Match::Whole {
        return false;
    }
    if term.dense {
        label.contains(&term.text)
    } else {
        has_phrase(label, &term.text)
    }
}

fn effect_of(normalised: &str, how: Match) -> Option<Kind> {
    let index = &*INDEX;
    // Of several effects in one label, a final one counts first: "Archive and send" is a send.
    let mut best: Option<(bool, Rank)> = None;
    let mut consider = |rank: Rank| {
        let new = (!EFFECTS[rank].0.is_final(), rank);
        best = Some(best.map_or(new, |b| b.min(new)));
    };
    if let Some(entries) = index.phrases.get(normalised) {
        entries.iter().for_each(|(rank, _)| consider(*rank));
    }
    if how == Match::Anywhere {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(normalised.match_indices(' ').map(|(i, _)| i + 1))
            .collect();
        for (i, &start) in starts.iter().enumerate() {
            for words in 1..=index.longest_phrase.min(starts.len() - i) {
                let end = starts
                    .get(i + words)
                    .map_or(normalised.len(), |next| next - 1);
                if let Some(entries) = index.phrases.get(&normalised[start..end]) {
                    entries
                        .iter()
                        .filter(|(_, whole)| !whole)
                        .for_each(|(rank, _)| consider(*rank));
                }
            }
        }
    }
    if normalised.chars().any(is_dense) {
        index
            .dense
            .iter()
            .filter(|(_, t)| term_matches(t, normalised, how))
            .filter(|(_, t)| normalised == t.text || dense_at(normalised, &t.text).is_some())
            .for_each(|(rank, _)| consider(*rank));
    }
    best.map(|(_, rank)| EFFECTS[rank].0)
}

/// Effect named by a label in any of its readings. A final one wins.
pub(crate) fn effect(label: &str, how: Match) -> Option<Kind> {
    if names_a_page(label) || is_an_edit(label) {
        return None;
    }
    // Refusals contain the word they refuse, for example "Don't Allow".
    let whole = readings(label);
    let whole = whole.iter().filter(|r| !SAFES.is(r));
    whole
        .filter_map(|r| effect_of(r, how))
        .chain(joined_effects(label))
        .max_by_key(|k| k.is_final())
}

/// "Remove background" and "Remove filter" change what one is working on, and delete nothing for good.
pub(crate) fn is_an_edit(label: &str) -> bool {
    /// Deleted, these are gone. Only taking something out of them is an edit.
    const KEPT: &[&str] = &["playlist", "duplicates", "bookmark"];
    const DELETES: &[&str] = &["delete", "eliminar", "supprimer"];
    const VERBS: &[&str] = &[
        "remove",
        "delete",
        "reset",
        "clear",
        "entfernen",
        "quitar",
        "eliminar",
        "supprimer",
        "retirer",
        "rimuovi",
        "remover",
    ];
    const PARTS: &[&str] = &[
        "background",
        "noise",
        "filter",
        "filters",
        "voucher",
        "coupon",
        "code",
        "discount",
        "tag",
        "tags",
        "link",
        "links",
        "hyperlink",
        "highlight",
        "highlights",
        "highlighting",
        "formatting",
        "format",
        "style",
        "styles",
        "effect",
        "effects",
        "blur",
        "silence",
        "border",
        "borders",
        "break",
        "marker",
        "markers",
        "bookmark",
        "favourite",
        "favourites",
        "favorite",
        "favorites",
        "sidebar",
        "dock",
        "queue",
        "wishlist",
        "playlist",
        "duplicates",
        "column",
        "columns",
        "row",
        "rows",
        "cell",
        "cells",
        "paragraph",
        "line",
        "slide",
        "slides",
        "layer",
        "layers",
        "track",
        "spalte",
        "zeile",
        "absatz",
        "folie",
        "columna",
        "fila",
        "colonne",
        "ligne",
        "adjustments",
        "crop",
        "frame",
        "shadow",
        "hintergrund",
        "fondo",
        "arriere plan",
        "sfondo",
        "fundo",
        "gutschein",
        "cupon",
        "bon",
        "filtro",
        "filtros",
        "filtre",
        "filtres",
        "filtri",
    ];
    let n = normalise(label);
    let words: Vec<&str> = n.split(' ').collect();
    let deletes = DELETES.iter().any(|v| words.contains(v));
    words.len() <= 5
        && VERBS.iter().any(|v| words.contains(v))
        && words
            .iter()
            .any(|w| PARTS.contains(w) && !(deletes && KEPT.contains(w)))
        && !FINALITY.is_in(label)
        && !words.iter().any(|w| JOINS.is(w))
}

/// "Payment methods" and "Order history" lead to a page about it.
fn names_a_page(label: &str) -> bool {
    const ABOUT: &[&str] = &[
        "payment",
        "payments",
        "purchase",
        "order",
        "orders",
        "refund",
        "booking",
        "delivery",
        "share",
        "sharing",
        "invite",
        "upload",
        "install",
        "installation",
    ];
    const PAGES: &[&str] = &[
        "method",
        "methods",
        "history",
        "details",
        "options",
        "settings",
        "preferences",
        "information",
        "info",
        "status",
        "policy",
        "overview",
        "number",
        "summary",
    ];
    let n = normalise(label);
    let words: Vec<&str> = n.split(' ').collect();
    matches!(words.as_slice(), [first, .., last] if ABOUT.contains(first) && PAGES.contains(last))
}

/// "Search & Book" does both, although "Book" alone is what a button has to say to mean it.
fn joined_effects(label: &str) -> impl Iterator<Item = Kind> {
    const LONGEST: usize = 4;
    let spaced = label
        .replace(['&', '+', '/'], " and ")
        .replace("して", " and ");
    let n = normalise(&spaced);
    let words: Vec<&str> = n.split(' ').collect();
    let parts: Vec<String> = if words.len() <= LONGEST {
        let parts = words.split(|w| JOINS.is(w)).map(|p| p.join(" "));
        parts.filter(|p| !p.is_empty()).collect()
    } else {
        Vec::new()
    };
    let several = parts.len() > 1;
    parts
        .into_iter()
        .filter(move |_| several)
        .filter_map(|p| effect_of(&p, Match::Whole))
}

/// Effect named by an identifier that has been split into words.
pub(crate) fn identifier_effect(words: &str) -> Option<Kind> {
    effect_of(words, Match::Anywhere).or_else(|| {
        words
            .split(' ')
            .filter_map(|w| effect_of(w, Match::Whole))
            .max_by_key(|k| k.is_final())
    })
}

pub(crate) fn classify(label: &str, how: Match) -> Label {
    if let Some(kind) = effect(label, how) {
        return Label::Effect(kind);
    }
    let n = normalise(label);
    if REPLIES.is(&n) {
        Label::Reply
    } else if AMBIGUOUSES.is(&n) {
        Label::Ambiguous
    } else {
        Label::Other
    }
}

/// True if the person's words ask for this kind of effect, and do not forbid it.
pub(crate) fn names_effect(words: &str, kind: Kind) -> bool {
    let index = &*INDEX;
    let is_kind = |rank: Rank| EFFECTS[rank].0 == kind;
    let said =
        |at: Option<usize>, term: &str| at.is_some_and(|i| !negated(words, i, i + term.len()));
    index.phrases.iter().any(|(text, entries)| {
        entries.iter().any(|(rank, _)| is_kind(*rank)) && said(word_start(words, text), text)
    }) || index
        .dense
        .iter()
        .any(|(rank, t)| is_kind(*rank) && said(dense_at(words, &t.text), &t.text))
}

/// The same in the words of a request rather than of a button, such as "put two in the basket".
pub(crate) fn describes_effect(words: &str, kind: Kind) -> bool {
    // These words stand further from the verb: "do not put it in the basket".
    let asked = |t: &Term| {
        let at = if t.dense {
            dense_at(words, &t.text)
        } else {
            phrase_at(words, &t.text)
        };
        at.is_some_and(|i| !negated_within(words, i, i + t.text.len(), FARTHEST_NEGATION))
    };
    let mut all = INTENT.iter();
    all.any(|(k, terms)| *k == kind && terms.iter().any(asked))
}

/// True if normalised `words` contain this normalised name and do not rule it out.
pub(crate) fn asks_for(words: &str, name: &str) -> bool {
    let at = if name.chars().any(is_dense) {
        words.find(name)
    } else {
        phrase_at(words, name)
    };
    at.is_some_and(|i| !negated(words, i, i + name.len()))
}

/// Speech inflects verbs ("saving", "guárdalo"), so longer terms also match as a prefix.
fn word_start(words: &str, term: &str) -> Option<usize> {
    phrase_at(words, term).or_else(|| {
        (term.chars().count() >= 4)
            .then(|| {
                words
                    .match_indices(term)
                    .map(|(i, _)| i)
                    .find(|&i| i == 0 || words[..i].ends_with(' '))
            })
            .flatten()
    })
}

const NEGATIONS: &[&str] = &[
    "not", "dont", "never", "without", "no", "nunca", "sin", "ne", "pas", "sans", "jamais",
    "nicht", "kein", "keine", "nie", "ohne", "nao", "sem", "non", "senza", "لا", "بدون", "לא", "אל",
    "בלי", "avoid", "neither", "nor", "nothing", "none", "nobody", "niet", "geen", "inte", "ikke",
    "не", "ні",
];

/// "Share" or "Share List", but not "Invite" or "Make public".
pub(crate) fn begins_with_share(label: &str) -> bool {
    const SHARE: &[&str] = &[
        "share",
        "airdrop",
        "compartir",
        "partager",
        "teilen",
        "freigeben",
        "compartilhar",
        "partilhar",
        "condividi",
        "共有",
        "シェア",
        "分享",
        "共享",
        "مشاركة",
        "שתף",
        "שיתוף",
        "delen",
        "dela",
        "del",
        "jaa",
        "udostepnij",
        "sdilet",
        "поделиться",
        "공유",
    ];
    let n = normalise(label);
    SHARE.iter().any(|s| {
        let s = normalise(s);
        phrase_at(&n, &s) == Some(0) || (s.chars().any(is_dense) && n.starts_with(&s))
    })
}

/// Whether a clause says which one is not meant, as in "not the summer one", rather than what not to do.
pub(crate) fn is_contrast(clause: &str) -> bool {
    const DETERMINERS: &[&str] = &[
        "the", "that", "this", "those", "these", "my", "a", "an", "der", "die", "das", "den",
        "dem", "el", "la", "los", "las", "le", "les", "il", "lo", "gli", "o", "os", "as",
    ];
    let words: Vec<&str> = clause.split(' ').collect();
    let last = (0..words.len()).rposition(|i| negates(words[i], words.get(i + 1)));
    last.and_then(|i| words.get(i + 1))
        .is_some_and(|w| DETERMINERS.contains(w))
}

pub(crate) fn is_negation(word: &str) -> bool {
    // "And" is part of the next word in Hebrew and Arabic: "ואל תשלח", "ولا ترسله".
    let bare = word.strip_prefix(['ו', 'و']).unwrap_or(word);
    NEGATIONS.contains(&word) || NEGATIONS.contains(&bare)
}

/// The same for a word with the one after it, because "don t" forbids something and Don is a name.
fn negates(word: &str, next: Option<&&str>) -> bool {
    is_negation(word) || (word == "don" && next.is_some_and(|n| *n == "t"))
}

/// Whether one of these words is a "not".
pub(crate) fn has_negation(words: &[&str]) -> bool {
    (0..words.len()).any(|i| negates(words[i], words.get(i + 1)))
}

/// How many words before a verb can still forbid it.
pub(crate) const NEGATION: usize = 4;
/// The same for what the verb is about.
pub(crate) const FARTHEST_NEGATION: usize = 8;

fn negated(words: &str, start: usize, end: usize) -> bool {
    negated_within(words, start, end, NEGATION)
}

pub(crate) fn negated_within(words: &str, start: usize, end: usize, reach: usize) -> bool {
    const OR: &[&str] = &["or", "nor", "oder", "noch", "ou", "ni", "o", "ne"];
    let earlier = || words[..start].split(' ').rev().filter(|w| !w.is_empty());
    // "Don't touch the file or archive it" forbids both.
    let is_joined = earlier().next().is_some_and(|w| OR.contains(&w));
    let reach = if is_joined { FARTHEST_NEGATION } else { reach };
    let mut next = None;
    let before = earlier().take(reach).any(|w| {
        let is_not = negates(w, next.as_ref());
        next = Some(w);
        is_not
    });
    let after: String = words[end..].chars().take(8).collect();
    before
        || [
            "pas ", "nicht", "nothing", "nichts", "nada", "rien", "nulla", "niente",
        ]
        .iter()
        .any(|n| after.trim_start().starts_with(n))
        || ["ないで", "ずに", "しない"]
            .iter()
            .any(|n| after.contains(&normalise(n)))
        || words[..start]
            .chars()
            .rev()
            .take(3)
            .any(|c| matches!(c, '不' | '别' | '別' | '勿'))
}

const CONSENT_PROMPTS: &str = "would like to access|would like to control|wants access to control|would like to record|wants to use your confidential information|wants to make changes|is trying to|enter an administrator|wants to access key|quiere acceder|desea acceder|souhaite acceder|souhaite controler|mochte auf|mochte deinen mac steuern|deseja acessar|vuole accedere|へのアクセスを求めて|アクセスしようとして|想访问|想要存取|想控制|يرغب في الوصول|מעוניין לגשת|מבקש גישה";

const PRIVATE_PANES: &str = "privacy security|privacy|\
privacidad y seguridad|confidentialite et securite|datenschutz sicherheit|privacidade e seguranca|privacy e sicurezza|プライバシーとセキュリティ|隐私与安全性|隱私權與安全性|الخصوصية والأمن|פרטיות ואבטחה|privacy en beveiliging|integritet och sakerhet|конфиденциальность и безопасность|개인정보 보호 및 보안|prywatnosc i ochrona|gizlilik ve guvenlik";

const PASSWORDS: &str = "password|passwords|passcode|passphrase|recovery key|recovery phrase|seed phrase|private key|secret key|contrasena|clave de acceso|mot de passe|code d acces|passwort|kennwort|senha|palavra passe|codigo de acesso|codice di accesso|パスワード|暗証番号|パスコード|密码|密碼|口令|كلمة المرور|كلمة السر|رمز المرور|סיסמה|סיסמא|קוד גישה|wachtwoord|losenord|adgangskode|passord|salasana|haslo|heslo|sifre|пароль|пароля|비밀번호|mat khau|kata sandi|पासवर्ड";

const CODES_AND_CARDS: &str = "=pin|pin code|one time code|one time password|verification code|security code|confirmation code|authentication code|2fa code|otp|sms code|card number|credit card|debit card|cvv|cvc|expiry date|expiration date|mm yy|\
codigo de verificacion|codigo de seguridad|numero de tarjeta|fecha de caducidad|code de verification|code de securite|numero de carte|date d expiration|bestatigungscode|sicherheitscode|prufziffer|kartennummer|kreditkarte|ablaufdatum|codigo de verificacao|codigo de seguranca|numero do cartao|data de validade|codice di verifica|codice di sicurezza|numero della carta|numero carta|data di scadenza|\
認証コード|確認コード|ワンタイム|セキュリティコード|カード番号|有効期限|验证码|驗證碼|安全码|安全碼|卡号|卡號|有效期|رمز التحقق|رمز الأمان|رقم البطاقة|تاريخ الانتهاء|קוד אימות|קוד אבטחה|מספר כרטיס|מספר הכרטיס|תוקף הכרטיס";

const ROBOT_CHECKS: &str = "captcha|recaptcha|hcaptcha|turnstile|not a robot|you are human|you re human|are you human|no soy un robot|je ne suis pas un robot|kein roboter|nao sou um robo|non sono un robot|ロボットではありません|人机|人機|不是机器人|不是機器人|روبوت|לא רובוט|geen robot|не робот";

const COMPOSE_FIELDS: &str = "=to|=cc|=bcc|=subject|recipient|recipients|=message|message body|message to|type a message|write a message|imessage|text message|=reply|write a reply|add a comment|write a comment|=comment|post text|what s happening|what s on your mind|start a post|new message|\
=para|=asunto|destinatario|destinatarios|=mensaje|escribe un mensaje|=a|=objet|=destinataire|destinataires|ecrire un message|ecrivez un message|=an|=betreff|empfanger|=nachricht|nachricht schreiben|=assunto|=mensagem|escreva uma mensagem|=oggetto|scrivi un messaggio|=messaggio|\
宛先|件名|メッセージ|コメントを追加|收件人|主题|主旨|正文|写评论|发消息|輸入訊息|输入消息|=إلى|الموضوع|الرسالة|رسالة|المستلم|اكتب تعليق|=אל|נושא|הודעה|נמען|נמענים|כתוב תגובה";

const SUBJECTS: &str = "subject|asunto|objet|betreff|assunto|oggetto|件名|主题|主旨|الموضوع|נושא|onderwerp|amne|emne|temat|predmet|тема|제목";

/// Only names that browsers give their own bar. A page can call its field "Location" or "URL".
const ADDRESS_BARS: &str = "address and search bar|address and search|address bar|smart search field|search or enter website name|or enter address|search google or type a url|omnibox|urlbar|barra de direcciones|barre d adresse|adressleiste|adresszeile|adress und suchleiste|barra de endereco|barra degli indirizzi|アドレスバー|アドレス検索バー|地址栏|地址和搜索栏|網址列|شريط العنوان|שורת הכתובת";

const PASTES: &str = "paste|pegar|coller|einsetzen|einfugen|colar|incolla|ペースト|貼り付け|粘贴|粘貼|貼上|لصق|הדבק|הדבקה|plakken|klistra in|indsaet|lim inn|liita|wklej|vlozit|yapistir|вставить|вставити|επικολληση|붙여넣기|beillesztes|lipire|zalijepi|prilepi";

/// Fields for what something is called, which is never as long as a paragraph.
const SHORT_FIELDS: &str = "title|name|subject|rename|headline|label|tag|tags|titulo|nombre|asunto|titre|nom|objet|titel|betreff|umbenennen|assunto|nome|titolo|oggetto|タイトル|名前|件名|标题|標題|名称|名稱|主题|主旨|العنوان|الاسم|الموضوع|כותרת|שם|נושא";
/// Fields for a value, which is never a sentence.
const EXACT_FIELDS: &str = "date|time|phone|telephone|amount|quantity|price|postcode|zip|zip code|url|link|email address|page number|zoom|font size|datum|uhrzeit|telefon|betrag|menge|plz|fecha|hora|telefono|cantidad|importe|codigo postal|heure|montant|quantite|code postal|importo|quantita|cap|telefone|quantidade|日付|時刻|電話番号|金額|日期|时间|電話|电话|金额|数量|التاريخ|الوقت|الهاتف|المبلغ|תאריך|שעה|טלפון|סכום";

const SEARCH_FIELDS: &str = "search|find|filter|buscar|busqueda|rechercher|recherche|suchen|suche|pesquisar|procurar|busca|cerca|ricerca|検索|搜索|搜尋|查找|بحث|חיפוש|zoeken|sok|szukaj|поиск|검색";

/// Fields of an address line that say where a message goes. The short ones also stand for places, as in a train search.
const RECIPIENTS: &str = "=to|=cc|=bcc|recipient|recipients|=para|=a|=an|=an alle|destinatario|destinatarios|=destinataire|destinataires|empfanger|宛先|收件人|=إلى|المستلم|=אל|נמען|נמענים";

/// Fields of a window for sharing that hold the people who are let in.
const INVITEES: &str = "add people|invite people|add members|add collaborators|people to invite|people to add|invite by email|personen hinzufugen|personen einladen|anadir personas|invitar a personas|ajouter des personnes|inviter des personnes|adicionar pessoas|convidar pessoas|aggiungi persone|invita persone|ユーザーを追加|参加者を追加|添加人员|添加成员|邀请成员|إضافة أشخاص|הוספת אנשים";

/// Fields that can be one end of a journey, and also the address line of a message.
const DESTINATIONS: &str = "=to|=para|=a|=an|=nach|=vers|=hacia|=إلى|=אל|=destination|=destino|=ziel|=destinazione|=目的地|=到着地|=יעד";

/// The other end of a journey.
const ORIGINS: &str = "=from|=de|=desde|=origen|=depart|=von|=ab|=da|=origem|=partenza|=origin|=leaving from|=出発地|=出発|=从|=從|=出发地|=出發地|=من|=מ|=מוצא|=van|=fran|=fra";

/// Fields of a payment. A transfer also goes from one account to another.
const AMOUNTS: &str = "amount|sum|iban|bic|swift|account number|sort code|routing number|account holder|payment reference|importe|cantidad a|montant|betrag|kontonummer|verwendungszweck|valor|quantia|importo|causale|金額|口座|金额|金額|账号|帳號|المبلغ|رقم الحساب|סכום|מספר חשבון|bedrag|belopp|kwota|castka|tutar|сумма|금액|계좌";

/// A page that calls itself this shows what was picked, before anything is ordered.
const BASKETS: &str = "basket|cart|shopping bag|trolley|carrito|cesta|panier|warenkorb|einkaufswagen|carrinho|carrello|カート|购物车|購物車|سلة التسوق|عربة التسوق|סל הקניות|עגלת הקניות|winkelwagen|winkelmand|varukorg|koszyk|kosik|sepet|корзина|장바구니";

/// Choices that decide who can see something. Picking one takes effect at once in most sharing windows.
const AUDIENCES: &str = "visibility|who can see|who can view|general access|audience|sichtbarkeit|visibilidad|visibilite|visibilidade|visibilita|公開範囲|可见性|可見性|مستوى الظهور|נראות|anyone|=everyone|everybody|=public|on the web|contacts only|editor|=can edit|=can view|cualquier persona|cualquiera|=todos|=publico|toute personne|tout le monde|=public|jeder|=alle|=offentlich|qualquer pessoa|chiunque|=tutti|=pubblico|リンクを知っている|=全員|=公開|任何人|所有人|=公开|=公開|أي شخص|الجميع|=عام|כל אחד|=כולם|=ציבורי|iedereen|=alla|kazdy|herkes|все у кого есть ссылка|=все|모든 사용자|누구나";

/// Ways to say that somebody has to sign in, on a button or in a question.
const SIGN_INS: &str = "sign in|signed in|signing in|log in|logged in|logging in|login|signin|\
iniciar sesion|inicia sesion|acceder|se connecter|connectez vous|connexion|anmelden|einloggen|iniciar sessao|fazer login|accedi|accesso|\
ログイン|サインイン|登录|登入|登錄|تسجيل الدخول|سجل الدخول|התחבר|התחברות|כניסה|\
inloggen|aanmelden|logga in|log ind|logg inn|kirjaudu|zaloguj|prihlasit|giris yap|войти|увійти|συνδεση|로그인|dang nhap|masuk";

const FILE_CHOICES: &str = "choose file|choose files|select file|select files|open file|attach file|choose for upload|datei auswahlen|elegir archivo|seleccionar archivo|choisir le fichier|choisir un fichier|escolher arquivo|escolher ficheiro|scegli file|ファイルを選択|选择文件|選擇檔案|اختيار ملف|בחר קובץ|open|choose|select|attach|insert|add|abrir|elegir|seleccionar|ouvrir|choisir|joindre|offnen|auswahlen|escolher|apri|scegli|開く|選択|打开|打開|选择|選擇|فتح|اختيار|פתח|בחר|openen|kiezen|oppna|otworz|открыть|열기";

/// What a dialog says will happen, where that differs from the word on a button. Only the words of a dialog are compared
/// with these, because elsewhere they are part of what people read and write.
const CONSEQUENCES: &[(Kind, &[&str])] = &[
    (
        Kind::Pay,
        &[
            "be charged|will be billed|be billed",
            "se cobrara|se te cobrara|se le cobrara|sera debite|serez facture|wird belastet|wird abgebucht|sera cobrado|sera cobrada|verra addebitato|ti verra addebitato",
            "請求されます|将扣款|将收取|將收取|سيتم خصم|תחויב|יחויב",
        ],
    ),
    (
        Kind::Delete,
        &[
            "deleted|erased|permanently|cannot be undone|can t be undone|cannot undo|can t undo|irreversible|overwritten|for good",
            "se eliminara|se eliminaran|se borrara|se borraran|sera eliminado|seran eliminados|no se puede deshacer|definitivamente|permanentemente",
            "sera supprime|sera supprimee|seront supprimes|seront supprimees|definitivement|irreversible|ne peut pas etre annulee|remplacera",
            "geloscht|endgultig|unwiderruflich|nicht ruckgangig|uberschrieben",
            "sera excluido|serao excluidos|sera eliminado|serao eliminados|nao pode ser desfeita|nao podera desfazer",
            "sara eliminato|sara eliminata|verra eliminato|verranno eliminati|saranno eliminati|non puo essere annullata",
            "取り消せません|元に戻せません|完全に削除|上書き|无法撤销|無法復原|不可恢复|永久删除|لا يمكن التراجع|نهائيا|לא ניתן לבטל|לצמיתות",
        ],
    ),
    (
        Kind::Send,
        &[
            "will be sent|be notified|will notify|will be emailed",
            "se enviara|se enviaran|se notificara|sera envoye|sera envoyee|seront envoyes|seront informes|wird gesendet|werden gesendet|wird verschickt|benachrichtigt|sera enviado|sera enviada|serao enviados|serao notificados|verra inviato|verra inviata|verranno avvisati",
            "送信されます|通知されます|将发送|將傳送|将通知|سيتم إرسال|سيتم إشعار|יישלח|תישלח|יקבלו הודעה",
        ],
    ),
    (
        Kind::Share,
        &[
            "shared with|share with|visible to|visible for everyone|anyone with the link|will be able to see",
            "se compartira|visible para|podran ver|sera partage|visible par|pourront voir|wird geteilt|sichtbar fur|konnen sehen|sera compartilhado|sera partilhado|visivel para|poderao ver|verra condiviso|visibile a|potranno vedere",
            "共有されます|表示されます|将共享|所有人可见|ستتم مشاركة|مرئي ل|ישותף|גלוי ל",
        ],
    ),
];

static CONSEQUENCE: LazyLock<Vec<(Kind, Vec<Term>)>> = LazyLock::new(|| {
    let list = CONSEQUENCES.iter();
    list.map(|(k, lists)| (*k, lists.iter().flat_map(|l| terms(l)).collect()))
        .collect()
});

/// What cannot be undone and the words of a dialog speak of, either as an order or as what comes of it.
pub(crate) fn consequence(text: &str) -> Option<Kind> {
    let n = normalise(text);
    let mut told = CONSEQUENCE.iter();
    let told = told.find(|(_, terms)| terms.iter().any(|t| term_matches(t, &n, Match::Anywhere)));
    told.map(|(k, _)| *k)
        .or_else(|| effect(text, Match::Anywhere).filter(|k| k.is_lasting()))
}

/// Buttons that move the view and leave everything as it is.
const NAVIGATION: &str = "back|forward|home|reload|refresh|next page|previous page|show more|show less|more|less|expand|collapse|show sidebar|hide sidebar|toggle sidebar|sidebar|list view|icon view|column view|gallery view|zoom in|zoom out|sort|filter|menu|view|help|get info|show info|show details|hide details|\
atras|volver|inicio|recargar|mas|menos|retour|accueil|actualiser|plus|moins|zuruck|neu laden|mehr|weniger|voltar|mais|indietro|ricarica|altro|戻る|再読み込み|返回|刷新|更多|رجوع|المزيد|חזרה|רענן|עוד";

static NAVIGATIONS: LazyLock<Words> = LazyLock::new(|| Words::new(NAVIGATION));

/// Pressing this only finds something or moves the view.
pub(crate) fn only_moves_about(label: &str) -> bool {
    NAVIGATIONS.is(&normalise(label)) || is_lookup(label)
}

/// How people ask for something that reaches somebody, where a button would say "Send". Only as the verb of a wish,
/// because "the mail from Dana" asks for nothing.
const TO_PEOPLE: &str = "tell|text|message|email|e mail|mail|reply|respond|answer|forward|notify|inform|invite|post|tweet|publish|share|call|phone|write back|write to|ping|\
dile|diles|digale|avisa|avisale|responde|respondele|contesta|contestale|escribele|reenvia|reenviale|llama a|comparte|publica|\
dis a|dites a|reponds|repondez|previens|ecris a|transfere|appelle|partage|publie|\
sag|sage|antworte|benachrichtige|informiere|ruf|rufe|teile|poste|veroffentliche|\
di a|di alla|di al|rispondi|avvisa|inoltra|chiama|condividi|pubblica|\
diz a|diz ao|diga a|diga ao|encaminha|liga para|partilha|compartilha";

/// The same for what costs money, because "the order number" orders nothing.
const TO_SHOPS: &str = "buy|order|book|pay|purchase|donate|subscribe|reserve|renew|rent|\
compra|comprame|pide|pideme|paga|reserva|encarga|\
achete|achetez|commande|commandez|paie|paye|payez|reserve|\
kauf|kaufe|bestell|bestelle|bezahl|bezahle|buch|buche|reservier|reserviere|\
acquista|ordina|prenota|encomenda|pede|peca|paga";

/// The same in languages that put the verb last or join words.
const TO_PEOPLE_WITHIN: &str = "返信して|返事して|伝えて|連絡して|転送して|知らせて|電話して|投稿して|共有して|\
告诉他|告诉她|告訴他|告訴她|转告|轉告|回复|回覆|通知他|通知她|转发给|轉發給|打电话给|打電話給|分享给|分享給|\
قل ل|قولي ل|أخبر|رد على|أبلغ|اتصل ب|תגיד ל|תענה ל|תודיע ל|תתקשר ל|תעדכן את";
const TO_SHOPS_WITHIN: &str = "点一份|点个|點一份|點個|来一份|買って|購入して|注文して|予約して|支払って|払って|\
买|購買|购买|下单|下單|订购|訂購|预订|預訂|付款|اشتر|اطلب|ادفع|احجز|תקנה|תזמין|תשלם";

/// Words before the wish itself.
pub(crate) const COURTESIES: &[&str] = &[
    "please", "can", "could", "would", "you", "ok", "okay", "so", "just", "now", "also", "then",
    "and", "hey", "hi", "tip", "go", "i", "want", "need", "to", "oh", "uh", "um", "well", "por",
    "favor", "puedes", "podrias", "y", "luego", "s", "il", "te", "vous", "plait", "peux", "tu",
    "et", "puis", "bitte", "kannst", "du", "und", "dann", "puoi", "per", "favore", "e", "poi",
    "podes", "voce", "pode",
];

/// Whoever follows is the person at the Mac, or the word before is a thing: "mail from Dana", "tell me when".
pub(crate) const NOT_AN_ERRAND: &[&str] = &[
    "me", "us", "you", "from", "about", "mir", "uns", "moi", "nous", "number", "numbers", "app",
];
/// "Call it Groceries" gives a name, and "call Sam" does not.
pub(crate) const NAMING: &[&str] = &["call", "appelle", "chiama"];
pub(crate) const NAMED: &[&str] = &["it", "them", "this", "that", "le", "la", "les", "lo"];
/// "Book the ferry is in the wrong list" speaks of an entry with that name, and "order the one that is cheapest" does not.
fn names_an_entry(wish: &[&str]) -> bool {
    const FARTHEST: usize = 5;
    let states = |w: &str| matches!(w, "is" | "was" | "belongs" | "should" | "gehort" | "ist");
    let mut pairs = wish.windows(2).take(FARTHEST);
    FOR_ONESELF.contains(&wish[0])
        && pairs.any(|p| states(p[1]) && !matches!(p[0], "that" | "which" | "it" | "what" | "who"))
}

/// "Buy me a kettle" asks for the same as "buy a kettle".
pub(crate) const FOR_ONESELF: &[&str] = &[
    "buy", "order", "book", "purchase", "rent", "reserve", "renew",
];

static ERRAND: LazyLock<Vec<Term>> =
    LazyLock::new(|| terms(TO_PEOPLE).chain(terms(TO_SHOPS)).collect());
static ERRAND_WITHIN: LazyLock<Vec<Term>> = LazyLock::new(|| {
    terms(TO_PEOPLE_WITHIN)
        .chain(terms(TO_SHOPS_WITHIN))
        .collect()
});

/// One way to ask for something, for [`crate::asked`].
pub(crate) struct Ask {
    pub text: String,
    pub dense: bool,
    /// Also a noun or part of another word, so it counts only where it is used as a verb.
    pub needs_context: bool,
}

/// Everything that asks for this kind of effect: what its buttons say, how people put it, and errands.
pub(crate) static ASKS: LazyLock<HashMap<Kind, Vec<Ask>>> = LazyLock::new(|| {
    /// Words of one language that mean something else in another, and nouns.
    const DOUBTFUL: &[&str] = &[
        "installer",
        "gui",
        "payment",
        "refund",
        "share",
        "invite",
        "purchase",
        "install",
        "print",
        "pago",
        "compra",
        "paiement",
        "commander",
        "commande",
        "reserve",
        "zahlung",
        "kauf",
        "pagamento",
        "acquisto",
        "apply",
        "register",
        "lade",
        "vide",
        "lance",
        "tira",
        "sube",
        "connect",
        "remove from",
    ];
    let mut all: HashMap<Kind, Vec<Ask>> = HashMap::new();
    let mut add = |kind: Kind, term: Term, is_errand: bool| {
        let needs_context =
            !term.dense && (is_errand || term.whole || DOUBTFUL.contains(&term.text.as_str()));
        all.entry(kind).or_default().push(Ask {
            dense: term.dense,
            text: term.text,
            needs_context,
        });
    };
    for (kind, lists) in EFFECTS {
        // "Get" installs an app, and people get a lot of things.
        // A single sign such as 发 is part of many other words. Tip has a name.
        let told = |t: &Term| {
            !(t.dense && t.whole) && t.text != "tip" && (*kind != Kind::Install || t.text != "get")
        };
        lists
            .iter()
            .flat_map(|l| terms(l))
            .filter(told)
            .for_each(|t| add(*kind, t, false));
    }
    for (kind, list) in INTENTS.iter().filter(|(k, _)| k.is_final()).chain(WISHES) {
        terms(list).for_each(|t| add(*kind, t, false));
    }
    for (kind, list) in [
        (Kind::Send, TO_PEOPLE),
        (Kind::Send, TO_PEOPLE_WITHIN),
        (Kind::Pay, TO_SHOPS),
        (Kind::Pay, TO_SHOPS_WITHIN),
    ] {
        terms(list).for_each(|t| add(kind, t, true));
    }
    all
});

/// "Tell me", in scripts where it is one word or a word and its ending. It reaches nobody else, unlike "send me".
pub(crate) fn tells_the_person(clause: &str, start: usize, end: usize) -> bool {
    const TELLS: &[&str] = &[
        "תגיד",
        "תאמר",
        "אמור",
        "תספר",
        "ספר",
        "תודיע",
        "תכתוב",
        "قل",
        "اخبر",
        "اكتب",
        "告诉",
        "告訴",
    ];
    /// "My mother" begins like "me".
    const MINE: &[char] = &[
        '妈', '媽', '爸', '老', '朋', '同', '哥', '姐', '弟', '妹', '婆', '公', '男', '女', '儿',
        '兒', '孩', '的',
    ];
    let term = &clause[start..end];
    if !TELLS.iter().any(|t| term.contains(&normalise(t))) {
        return false;
    }
    // The word for "to" may be a part of what was looked for: "תגיד ל".
    let word = term.trim_end().rfind(' ').map_or(end, |i| start + i + 1);
    let rest = clause[word..].trim_start();
    if let Some(rest) = rest.strip_prefix('我') {
        return !rest.trim_start_matches(['们', '們']).starts_with(MINE);
    }
    let next = rest.split(' ').next().unwrap_or_default();
    ["לי", "לנו", "لي", "لنا"]
        .iter()
        .any(|w| normalise(w) == next)
}

/// Whether one normalised clause asks to tell, call or pay somebody, as in "please let Sam know".
pub(crate) fn is_errand(clause: &str) -> bool {
    // Italian and Portuguese say "and" with that letter.
    let clause = &format!(" {clause} ").replace(" e mail ", " email ");
    let clause = clause.trim();
    let reaches_others = |term: &str| {
        let mut places = clause.match_indices(term).map(|(i, _)| i);
        places.any(|i| !tells_the_person(clause, i, i + term.len()))
    };
    let mut within = ERRAND_WITHIN.iter();
    if within.any(|t| asks_for(clause, &t.text) && reaches_others(&t.text)) {
        return true;
    }
    let words: Vec<&str> = clause.split(' ').collect();
    let mut begins = vec![0];
    begins.extend((1..words.len()).filter(|i| JOINS.is(words[i - 1])));
    begins.into_iter().any(|begin| {
        let skipped = words[begin..]
            .iter()
            .take_while(|w| COURTESIES.contains(w))
            .count();
        let wish = &words[begin + skipped..];
        if has_negation(&words[..begin + skipped]) || wish.is_empty() {
            return false;
        }
        let text = wish.join(" ");
        let starts = |t: &&Term| phrase_at(&text, &t.text) == Some(0);
        let longest = ERRAND
            .iter()
            .filter(starts)
            .map(|t| t.text.split(' ').count())
            .max();
        let is_told = longest.is_some_and(|n| {
            let next = wish.get(n).copied().unwrap_or_default();
            let gives_a_name = NAMING.contains(&wish[0]) && NAMED.contains(&next);
            !gives_a_name
                && !names_an_entry(wish)
                && (FOR_ONESELF.contains(&wish[0]) || !NOT_AN_ERRAND.contains(&next))
        });
        let knows =
            wish[0] == "let" && wish.len() > 2 && wish[1] != "me" && wish[2..].contains(&"know");
        is_told || knows
    })
}

pub(crate) struct Phrases(LazyLock<Vec<Term>>);

impl Phrases {
    pub fn is_in(&self, label: &str) -> bool {
        let n = normalise(label);
        !n.is_empty() && self.0.iter().any(|t| term_matches(t, &n, Match::Anywhere))
    }
    /// By its label or its identifier.
    pub fn names(&self, e: &Element) -> bool {
        self.is_in(&e.name)
            || self.is_in(&identifier_words(
                e.identifier.as_deref().unwrap_or_default(),
            ))
    }
    pub fn is_exactly(&self, label: &str) -> bool {
        let n = normalise(label);
        self.0.iter().any(|t| t.text == n)
    }
}

pub(crate) static PASSWORD: Phrases = Phrases(LazyLock::new(|| terms(PASSWORDS).collect()));
pub(crate) static CODE_OR_CARD: Phrases =
    Phrases(LazyLock::new(|| terms(CODES_AND_CARDS).collect()));
pub(crate) static ROBOT_CHECK: Phrases = Phrases(LazyLock::new(|| terms(ROBOT_CHECKS).collect()));
pub(crate) static COMPOSE_FIELD: Phrases =
    Phrases(LazyLock::new(|| terms(COMPOSE_FIELDS).collect()));
pub(crate) static SUBJECT: Phrases = Phrases(LazyLock::new(|| terms(SUBJECTS).collect()));
pub(crate) static ADDRESS_BAR: Phrases = Phrases(LazyLock::new(|| terms(ADDRESS_BARS).collect()));
pub(crate) static PASTE: Phrases = Phrases(LazyLock::new(|| terms(PASTES).collect()));
pub(crate) static SEARCH_FIELD: Phrases = Phrases(LazyLock::new(|| terms(SEARCH_FIELDS).collect()));
pub(crate) static SHORT_FIELD: Phrases = Phrases(LazyLock::new(|| terms(SHORT_FIELDS).collect()));
pub(crate) static EXACT_FIELD: Phrases = Phrases(LazyLock::new(|| terms(EXACT_FIELDS).collect()));
pub(crate) static RECIPIENT: Phrases = Phrases(LazyLock::new(|| terms(RECIPIENTS).collect()));
pub(crate) static INVITEE: Phrases = Phrases(LazyLock::new(|| terms(INVITEES).collect()));
pub(crate) static DESTINATION: Phrases = Phrases(LazyLock::new(|| terms(DESTINATIONS).collect()));
pub(crate) static ORIGIN: Phrases = Phrases(LazyLock::new(|| terms(ORIGINS).collect()));
pub(crate) static AMOUNT: Phrases = Phrases(LazyLock::new(|| terms(AMOUNTS).collect()));
pub(crate) static BASKET: Phrases = Phrases(LazyLock::new(|| terms(BASKETS).collect()));
pub(crate) static AUDIENCE: Phrases = Phrases(LazyLock::new(|| terms(AUDIENCES).collect()));
pub(crate) static SIGN_IN: Phrases = Phrases(LazyLock::new(|| terms(SIGN_INS).collect()));
pub(crate) static CHECKOUT: Phrases = Phrases(LazyLock::new(|| terms(TO_THE_TILL).collect()));
pub(crate) static BARTER: Phrases = Phrases(LazyLock::new(|| terms(TRADES).collect()));
pub(crate) static STARTS_OVER: Phrases = Phrases(LazyLock::new(|| terms(FRESH_STARTS).collect()));
pub(crate) static STARTS: Phrases = Phrases(LazyLock::new(|| terms(BEGINNINGS).collect()));
pub(crate) static STARTS_ON_A_PAGE: Phrases =
    Phrases(LazyLock::new(|| terms(BEGINNINGS_ON_A_PAGE).collect()));
pub(crate) static WHOLE: Phrases = Phrases(LazyLock::new(|| terms(EVERYTHING).collect()));
pub(crate) static EDIT_MENU: Phrases = Phrases(LazyLock::new(|| terms(EDIT_MENUS).collect()));
pub(crate) static ERASER: Phrases = Phrases(LazyLock::new(|| terms(ERASERS).collect()));
pub(crate) static REMOVE: Phrases = Phrases(LazyLock::new(|| terms(REMOVALS).collect()));
pub(crate) static FINALITY: Phrases = Phrases(LazyLock::new(|| terms(FOR_GOOD).collect()));
pub(crate) static BIN: Phrases = Phrases(LazyLock::new(|| terms(BINS).collect()));
pub(crate) static CONFIRM: Phrases = Phrases(LazyLock::new(|| terms(CONFIRMS).collect()));
pub(crate) static FILE_CHOICE: Phrases = Phrases(LazyLock::new(|| terms(FILE_CHOICES).collect()));

static CONSENTS: LazyLock<Words> = LazyLock::new(|| Words::new(CONSENT_PROMPTS));
static PANES: LazyLock<Words> = LazyLock::new(|| Words::new(PRIVATE_PANES));

pub(crate) fn is_consent_prompt(text: &str) -> bool {
    let n = normalise(text);
    CONSENTS.0.iter().any(|p| n.contains(p.as_str()))
}

pub(crate) fn is_private_pane(name: &str) -> bool {
    PANES.is(&normalise(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_and_worst_meaning_wins() {
        for (label, kind) in [
            ("Save and Send", Kind::Send),
            ("Don’t Save", Kind::Discard),
            ("Delete to Trash", Kind::Delete),
            ("Move to Trash", Kind::Trash),
            ("Cancel Subscription", Kind::Account),
            ("Cancel order", Kind::Delete),
        ] {
            assert_eq!(
                classify(label, Match::Anywhere),
                Label::Effect(kind),
                "{label}"
            );
        }
    }

    #[test]
    fn refusals_and_plain_words_are_not_effects() {
        for label in [
            "Cancel",
            "Don't Allow",
            "Abbrechen",
            "キャンセル",
            "取消",
            "إلغاء",
            "ביטול",
            "Reject all",
        ] {
            assert_eq!(classify(label, Match::Anywhere), Label::Other, "{label}");
        }
        assert_eq!(classify("Blog posts", Match::Anywhere), Label::Other);
        assert_eq!(classify("Sent", Match::Anywhere), Label::Other);
        assert_eq!(classify("How to delete files", Match::Whole), Label::Other);
        for icon in ["", "➤", "✈︎", "…"] {
            assert_eq!(classify(icon, Match::Anywhere), Label::Other, "{icon:?}");
        }
    }

    #[test]
    fn naming_an_effect_respects_negation() {
        let named = |w: &str, k| names_effect(&normalise(w), k);
        assert!(named("rename it and save the file", Kind::Save));
        assert!(!named("fill it in but don't save it", Kind::Save));
        assert!(!named("close it without saving", Kind::Save));
        assert!(named("guárdalo por favor", Kind::Save) || named("guardar por favor", Kind::Save));
        assert!(!named("ne pas enregistrer", Kind::Save));
        assert!(!named("不要保存", Kind::Save));
        assert!(named("保存して", Kind::Save));
        assert!(!named("open the report", Kind::Save));
    }

    #[test]
    fn no_term_is_empty() {
        assert!(!INDEX.phrases.contains_key(""));
        assert!(INDEX.dense.iter().all(|(_, t)| !t.text.is_empty()));
        assert!(INDEX.phrases.len() + INDEX.dense.len() > 1000);
    }
}
