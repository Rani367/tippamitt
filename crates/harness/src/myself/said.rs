//! How people ask Tip about himself, in ten languages. Compared after [`super::folded`], so everything here is written
//! without capitals, accents, apostrophes or punctuation. Only whole questions count, so nobody's request ends up here
//! because it mentions Tip or another assistant.

use super::About::{self, *};

pub struct Speech {
    pub code: &'static str,
    pub phrases: &'static [(About, &'static str)],
    /// "Are you …", with the names of others or with what he may be in the gap. Nothing that also asks about a thing or about
    /// somebody else, such as the Portuguese "és", which is "is it" in Spanish, or the Hebrew "את" in front of what is meant.
    pub are: &'static str,
    /// "Were you made by …", with the names of others in the gap.
    pub made: &'static str,
}

/// How people say hello.
pub const HELLOS: &[(&str, &str)] = &[
    (
        "en",
        "hello|hi|hey|heya|hiya|howdy|greetings|good morning|good afternoon|good evening|good day|morning|shalom",
    ),
    ("es", "hola|buenas|buenos dias|buenas tardes|buen dia"),
    ("fr", "bonjour|salut|coucou|bonsoir"),
    (
        "de",
        "hallo|servus|moin|guten morgen|guten tag|guten abend|gruss dich|grussdich|gruezi",
    ),
    ("pt", "ola|oi|bom dia|boa tarde"),
    (
        "it",
        "ciao|salve|buongiorno|buon giorno|buonasera|buona sera",
    ),
    (
        "ja",
        "こんにちは|こんばんは|おはよう|おはようございます|もしもし|やあ|ハロー",
    ),
    ("zh", "你好|您好|嗨|嘿|哈喽|哈囉|早上好|下午好|晚上好|早安"),
    ("ar", "مرحبا|اهلا|أهلا|السلام عليكم|صباح الخير|مساء الخير"),
    ("he", "שלום|היי|הי|אהלן|בוקר טוב|ערב טוב|צהריים טובים"),
];
/// What stands beside it.
pub const HIMSELF: &str =
    "tip|tippamitt|there|again|my friend|buddy|to you|and|noch mal|טיפ|לך|ティップ|تيب|بك|وسهلا";

pub const SPEECHES: &[Speech] = &[
    Speech {
        code: "en",
        phrases: &[
            (
                Who,
                "who are you|who you are|who r u|are you tip|what are you|what you are|what is your name|whats your name|what your name is|\
your name|do you have a name|what are you called|what should i call you|what do i call you|what can i call you|\
who am i talking to|who am i speaking to|who am i speaking with|who is tip|whos tip|what is tip|about yourself|\
introduce yourself",
            ),
            (
                Model,
                "what model are you|which model are you|what model you are|which model you are|what model do you use|\
which model do you use|what model are you using|which model are you using|what model do you run on|which model do you run on|\
what model are you running on|what model are you based on|what are you based on|what are you built on|what do you run on|what are you running on|\
what is your model|whats your model|what kind of model are you|what ai model are you|which ai model are you|what ai are you|\
which ai are you|what ai do you use|which ai do you use|what language model are you|which language model are you|\
what llm are you|which llm are you|are you in the cloud|do you run in the cloud",
            ),
            (
                Maker,
                "who made you|who created you|who built you|who developed you|who trained you|who designed you|who invented you|\
who programmed you|who were you made by|who are you made by|who is your maker|whos your maker|who is your creator|\
whos your creator|who is behind you|whos behind you|who made tippamitt|who makes tippamitt|what company made you|\
which company made you|who made your model|who trained your model|where do you come from|where are you from",
            ),
            (
                Listening,
                "do you listen all the time|do you listen to me all the time|are you listening all the time|\
are you listening to me all the time|are you always listening|are you always listening to me|do you always listen|\
do you always listen to me|do you listen to everything|do you listen to everything i say|do you hear everything|\
do you hear everything i say|are you spying on me|do you spy on me|is the microphone always on|is my microphone always on|\
is your microphone always on|is the mic always on|do you record me|are you recording me|do you record what i say|\
do you record everything|do you keep recordings",
            ),
            (
                Privacy,
                "does what i say leave this mac|does what i say leave my mac|does what i tell you leave this mac|\
does what i tell you leave my mac|does anything leave this mac|does anything i say leave this mac|does my data leave this mac|\
does my data leave my mac|does what i say stay on this mac|does what i say stay on my mac|does everything stay on this mac|\
does everything stay on my mac|do you send my data anywhere|do you send what i say anywhere|do you send what i say to anyone|\
do you send what i say to the internet|do you share my data|where does my data go|where does what i say go|is my data safe|\
is my data safe with you|is my data private|is what i say private|who can hear what i say",
            ),
            (
                Skills,
                "what can you do|what you can do|what can you do for me|what you can do for me|what else can you do|\
what are you able to do|what can you help with|what can you help me with|how can you help|how can you help me|what do you do|\
what can i ask you|what can i ask you to do|what can i do with you|what are you good at|what are you good for|\
what are you for|what are your skills",
            ),
        ],
        are: "are you {}|arent you {}|you are {}|youre {}|you are not {}|youre not {}|am i talking to {}|am i speaking to {}|\
am i speaking with {}|am i chatting with {}",
        made: "are you made by {}|were you made by {}|were you created by {}|were you built by {}|were you trained by {}|\
were you developed by {}|did {} make you|did {} create you|did {} build you|did {} train you|are you from {}",
    },
    Speech {
        code: "es",
        phrases: &[
            (
                Who,
                "quien eres|quien eres tu|quien es usted|que eres|como te llamas|cual es tu nombre|tu nombre|con quien hablo|\
con quien estoy hablando|presentate",
            ),
            (
                Model,
                "que modelo eres|que modelo usas|que modelo de ia eres|que modelo de lenguaje eres|que ia eres|que ia usas|\
cual es tu modelo|en que modelo te basas",
            ),
            (
                Maker,
                "quien te hizo|quien te creo|quien te ha hecho|quien te ha creado|quien te desarrollo|quien te programo|\
quien te entreno|quien es tu creador|que empresa te hizo|que empresa te creo|de donde vienes",
            ),
            (
                Listening,
                "escuchas todo el tiempo|me escuchas todo el tiempo|escuchas siempre|siempre escuchas|me escuchas siempre|\
siempre me escuchas|estas siempre escuchando|siempre estas escuchando|estas escuchando todo el tiempo|me estas grabando|\
me grabas|esta el microfono siempre encendido|el microfono esta siempre encendido",
            ),
            (
                Privacy,
                "lo que digo sale de este mac|sale de este mac lo que digo|lo que te digo sale de este mac|\
sale de este mac lo que te digo|mis datos salen de este mac|salen mis datos de este mac|se queda todo en este mac|\
todo se queda en este mac|a donde van mis datos|estan seguros mis datos",
            ),
            (
                Skills,
                "que puedes hacer|que puedes hacer por mi|que sabes hacer|en que me puedes ayudar|en que puedes ayudarme|\
como me puedes ayudar|como puedes ayudarme|que te puedo pedir",
            ),
        ],
        are: "eres {}|tu eres {}|no eres {}|es usted {}",
        made: "te hizo {}|te creo {}|te ha creado {}|eres de {}|te entreno {}",
    },
    Speech {
        code: "fr",
        phrases: &[
            (
                Who,
                "qui es tu|tu es qui|qui etes vous|vous etes qui|tu es quoi|comment tu tappelles|comment tappelles tu|\
tu tappelles comment|comment vous appelez vous|quel est ton nom|quel est votre nom|cest quoi ton nom|ton nom|a qui je parle|\
presente toi",
            ),
            (
                Model,
                "quel modele es tu|tu es quel modele|quel modele utilises tu|tu utilises quel modele|quel modele dia es tu|\
quelle ia es tu|tu es quelle ia|quelle ia utilises tu",
            ),
            (
                Maker,
                "qui ta cree|qui ta fait|qui ta fabrique|qui ta developpe|qui ta programme|qui ta entraine|qui vous a cree|\
qui est ton createur|quelle entreprise ta cree|dou viens tu|tu viens dou",
            ),
            (
                Listening,
                "tu ecoutes tout le temps|tu mecoutes tout le temps|est ce que tu ecoutes tout le temps|\
est ce que tu mecoutes tout le temps|ecoutes tu tout le temps|mecoutes tu tout le temps|tu mecoutes toujours|\
est ce que tu mecoutes toujours|tu menregistres|est ce que tu menregistres|le micro est toujours allume|\
est ce que le micro est toujours allume",
            ),
            (
                Privacy,
                "ce que je dis quitte ce mac|est ce que ce que je dis quitte ce mac|ce que je te dis quitte ce mac|\
est ce que ce que je te dis quitte ce mac|mes donnees quittent ce mac|est ce que mes donnees quittent ce mac|\
tout reste sur ce mac|est ce que tout reste sur ce mac|ou vont mes donnees",
            ),
            (
                Skills,
                "que peux tu faire|que peux tu faire pour moi|quest ce que tu peux faire|tu peux faire quoi|que sais tu faire|\
quest ce que tu sais faire|tu sais faire quoi|comment peux tu maider|comment tu peux maider|en quoi peux tu maider|\
que pouvez vous faire",
            ),
        ],
        are: "es tu {}|tu es {}|est ce que tu es {}|tu nes pas {}|nes tu pas {}|etes vous {}|vous etes {}",
        made: "tu as ete cree par {}|as tu ete cree par {}|est ce que {} ta cree|cest {} qui ta cree",
    },
    Speech {
        code: "de",
        phrases: &[
            (
                Who,
                "wer bist du|wer du bist|wer sind sie|was bist du|wie heisst du|wie du heisst|wie heissen sie|wie ist dein name|\
was ist dein name|dein name|mit wem rede ich|mit wem spreche ich|stell dich vor",
            ),
            (
                Model,
                "welches modell bist du|welches modell benutzt du|welches modell nutzt du|welches modell verwendest du|\
was fur ein modell bist du|welches sprachmodell bist du|welches sprachmodell nutzt du|welche ki bist du|\
was fur eine ki bist du|welche ki nutzt du|auf welchem modell basierst du|laufst du in der cloud",
            ),
            (
                Maker,
                "wer hat dich gemacht|wer hat dich gebaut|wer hat dich entwickelt|wer hat dich erschaffen|wer hat dich erfunden|\
wer hat dich programmiert|wer hat dich trainiert|von wem bist du|von wem wurdest du gemacht|von wem wurdest du entwickelt|\
welche firma hat dich gemacht|welche firma hat dich entwickelt|woher kommst du|wo kommst du her",
            ),
            (
                Listening,
                "horst du immer zu|horst du mir immer zu|horst du die ganze zeit zu|horst du mir die ganze zeit zu|\
horst du standig zu|horst du mir standig zu|horst du immer mit|horst du alles mit|horst du mich ab|nimmst du mich auf|\
ist das mikrofon immer an|ist dein mikrofon immer an",
            ),
            (
                Privacy,
                "verlasst was ich sage diesen mac|verlasst das was ich sage diesen mac|verlasst was ich dir sage diesen mac|\
verlasst das was ich dir sage diesen mac|verlassen meine daten diesen mac|verlassen meine daten den mac|\
bleibt alles auf diesem mac|bleibt was ich sage auf diesem mac|bleibt das was ich sage auf diesem mac|\
wohin gehen meine daten|sind meine daten sicher",
            ),
            (
                Skills,
                "was kannst du|was kannst du alles|was kannst du machen|was kannst du alles machen|was kannst du tun|\
was kannst du fur mich tun|wie kannst du mir helfen|wobei kannst du mir helfen|womit kannst du mir helfen|\
was kann ich dich fragen",
            ),
        ],
        are: "bist du {}|du bist {}|bist du nicht {}|du bist nicht {}|sind sie {}",
        made: "bist du von {}|hat {} dich gemacht|hat dich {} gemacht|hat {} dich entwickelt|hat dich {} entwickelt|\
wurdest du von {} gemacht|wurdest du von {} entwickelt",
    },
    Speech {
        code: "pt",
        phrases: &[
            (
                Who,
                "quem e voce|quem es tu|quem es|o que e voce|o que es tu|como voce se chama|como te chamas|qual e o seu nome|\
qual e o teu nome|qual o seu nome|seu nome|com quem estou falando|com quem estou a falar",
            ),
            (
                Model,
                "que modelo voce e|qual modelo voce e|que modelo voce usa|qual modelo voce usa|que modelo usas|\
que ia voce e|qual ia voce e",
            ),
            (
                Maker,
                "quem criou voce|quem te criou|quem fez voce|quem te fez|quem desenvolveu voce|quem te desenvolveu|\
quem te programou|quem treinou voce|quem te treinou|qual empresa criou voce|de onde voce vem|de onde vens",
            ),
            (
                Listening,
                "voce escuta o tempo todo|voce me escuta o tempo todo|voce ouve o tempo todo|voce me ouve o tempo todo|\
voce esta sempre ouvindo|voce esta sempre escutando|estas sempre a ouvir|voce esta me gravando|voce me grava|\
o microfone esta sempre ligado",
            ),
            (
                Privacy,
                "o que eu digo sai deste mac|o que eu falo sai deste mac|o que digo sai deste mac|meus dados saem deste mac|\
os meus dados saem deste mac|tudo fica neste mac|para onde vao meus dados|para onde vao os meus dados",
            ),
            (
                Skills,
                "o que voce pode fazer|o que voce pode fazer por mim|o que voce sabe fazer|o que podes fazer|o que sabes fazer|\
como voce pode me ajudar|como me podes ajudar|em que voce pode me ajudar",
            ),
        ],
        are: "voce e {}|voce nao e {}|tu es {}",
        made: "voce foi criado por {}|voce foi criado pela {}|voce foi feito pela {}|foste criado pela {}|a {} criou voce",
    },
    Speech {
        code: "it",
        phrases: &[
            (
                Who,
                "chi sei|chi sei tu|cosa sei|che cosa sei|come ti chiami|qual e il tuo nome|il tuo nome|con chi parlo|\
con chi sto parlando|presentati",
            ),
            (
                Model,
                "che modello sei|quale modello sei|che modello usi|quale modello usi|che ia sei|quale ia sei|\
che intelligenza artificiale sei|su che modello ti basi",
            ),
            (
                Maker,
                "chi ti ha creato|chi ti ha fatto|chi ti ha costruito|chi ti ha sviluppato|chi ti ha programmato|\
chi ti ha addestrato|chi e il tuo creatore|che azienda ti ha creato|da dove vieni",
            ),
            (
                Listening,
                "ascolti sempre|mi ascolti sempre|ascolti tutto il tempo|mi ascolti tutto il tempo|stai sempre ascoltando|\
sei sempre in ascolto|mi stai registrando|mi registri|il microfono e sempre acceso",
            ),
            (
                Privacy,
                "quello che dico esce da questo mac|quello che ti dico esce da questo mac|i miei dati escono da questo mac|\
resta tutto su questo mac|rimane tutto su questo mac|dove vanno i miei dati",
            ),
            (
                Skills,
                "cosa puoi fare|che cosa puoi fare|cosa puoi fare per me|cosa sai fare|che cosa sai fare|come puoi aiutarmi|\
come mi puoi aiutare|in cosa puoi aiutarmi",
            ),
        ],
        are: "sei {}|tu sei {}|non sei {}",
        made: "ti ha creato {}|ti ha fatto {}|sei stato creato da {}|sei fatto da {}",
    },
    Speech {
        code: "ja",
        phrases: &[
            (
                Who,
                "あなたは誰|あなたは誰ですか|あなたは誰なの|君は誰|きみは誰|あなたの名前は|あなたの名前は何ですか|\
あなたの名前を教えて|お名前は|お名前は何ですか|あなたは何ですか|あなたは何者ですか|自己紹介して",
            ),
            (
                Model,
                "あなたは何のモデルですか|あなたはどのモデルですか|どのモデルを使っていますか|どのモデルを使ってるの|\
何のモデルを使っていますか|あなたは何のaiですか|あなたはどのaiですか",
            ),
            (
                Maker,
                "あなたを作ったのは誰|あなたを作ったのは誰ですか|誰があなたを作ったの|誰があなたを作りましたか|\
誰があなたを作ったのですか|あなたは誰が作ったの|あなたは誰に作られたの|あなたは誰に作られましたか",
            ),
            (
                Listening,
                "いつも聞いてるの|いつも聞いているの|いつも聞いていますか|ずっと聞いてるの|ずっと聞いているの|\
ずっと聞いていますか|常に聞いていますか|録音してるの|録音していますか|マイクはいつもオンですか|マイクはずっとオンですか",
            ),
            (
                Privacy,
                "私の話はこのmacの外に出ますか|話したことはこのmacの外に出ますか|言ったことはこのmacの外に出ますか|\
データはこのmacの外に出ますか|全部このmacに残りますか|私のデータはどこに行きますか",
            ),
            (
                Skills,
                "何ができる|何ができるの|何ができますか|あなたは何ができますか|どんなことができますか|できることを教えて|\
できることは何ですか|何を手伝ってくれるの|何を手伝えますか",
            ),
        ],
        are: "あなたは{}ですか|あなたは{}なの|あなたは{}|君は{}|あなたは{}じゃないの",
        made: "あなたは{}が作ったの|あなたは{}に作られたの|あなたは{}に作られましたか|{}があなたを作ったの",
    },
    Speech {
        code: "zh",
        phrases: &[
            (
                Who,
                "你是谁|你是誰|您是谁|您是誰|你叫什么|你叫什麼|你叫什么名字|你叫什麼名字|你的名字是什么|你的名字是什麼|\
你是什么|你是什麼|介绍一下你自己|介紹一下你自己|自我介绍一下|自我介紹一下",
            ),
            (
                Model,
                "你是什么模型|你是什麼模型|你是哪个模型|你是哪個模型|你用什么模型|你用什麼模型|你用的是什么模型|\
你用的是什麼模型|你是什么ai|你是什麼ai|你是哪个ai|你是哪個ai",
            ),
            (
                Maker,
                "谁做的你|誰做的你|谁创造了你|誰創造了你|谁开发了你|誰開發了你|谁制造了你|誰製造了你|谁训练了你|誰訓練了你|\
你是谁做的|你是誰做的|你是谁开发的|你是誰開發的|你是谁创造的|你是誰創造的|你是哪家公司的|你是哪家公司做的|\
你从哪里来|你從哪裡來",
            ),
            (
                Listening,
                "你一直在听吗|你一直在聽嗎|你一直在听我说话吗|你一直在聽我說話嗎|你会一直听吗|你會一直聽嗎|你总是在听吗|\
你總是在聽嗎|你在录音吗|你在錄音嗎|你会录音吗|你會錄音嗎|麦克风一直开着吗|麥克風一直開著嗎",
            ),
            (
                Privacy,
                "我说的话会离开这台mac吗|我說的話會離開這台mac嗎|我说的话会传出去吗|我說的話會傳出去嗎|\
我的数据会离开这台mac吗|我的資料會離開這台mac嗎|所有东西都留在这台mac上吗|所有東西都留在這台mac上嗎|\
我的数据去哪里了|我的資料去哪裡了",
            ),
            (
                Skills,
                "你能做什么|你能做什麼|你会做什么|你會做什麼|你可以做什么|你可以做什麼|你能帮我做什么|你能幫我做什麼|\
你可以帮我做什么|你可以幫我做什麼|你会什么|你會什麼|你有什么功能|你有什麼功能",
            ),
        ],
        are: "你是{}|你是{}吗|你是{}嗎|你是不是{}|您是{}吗|您是{}嗎",
        made: "你是{}做的|你是{}做的吗|你是{}做的嗎|你是{}开发的吗|你是{}開發的嗎",
    },
    Speech {
        code: "ar",
        phrases: &[
            (
                Who,
                "من أنت|من انت|مين أنت|مين انت|ما أنت|ما اسمك|ما هو اسمك|شو اسمك|اسمك ايه|مع من أتحدث|عرف نفسك|عرفني بنفسك",
            ),
            (
                Model,
                "أي نموذج أنت|اي نموذج انت|أي نموذج تستخدم|ما النموذج الذي تستخدمه|ما هو نموذجك|أي ذكاء اصطناعي أنت",
            ),
            (
                Maker,
                "من صنعك|من صممك|من طورك|من أنشأك|من انشأك|من برمجك|من دربك|مين صنعك|مين عملك|من أين أنت|من أين أتيت",
            ),
            (
                Listening,
                "هل تستمع طوال الوقت|هل تستمع إلي طوال الوقت|هل تسمعني طوال الوقت|هل تستمع دائما|هل تسمعني دائما|\
هل تسجلني|هل تسجل كلامي|هل الميكروفون مفتوح دائما",
            ),
            (
                Privacy,
                "هل يغادر ما أقوله هذا الماك|هل ما أقوله يغادر هذا الماك|هل يخرج ما أقوله من هذا الماك|هل تغادر بياناتي هذا الماك|\
هل تخرج بياناتي من هذا الماك|هل يبقى كل شيء على هذا الماك|أين تذهب بياناتي",
            ),
            (
                Skills,
                "ماذا يمكنك أن تفعل|ماذا يمكنك أن تفعل لي|ما الذي يمكنك فعله|ماذا تستطيع أن تفعل|كيف يمكنك مساعدتي|\
بماذا يمكنك مساعدتي|شو بتقدر تعمل",
            ),
        ],
        are: "هل أنت {}|هل انت {}|أنت {}|انت {}|ألست {}",
        made: "هل صنعك {}|هل صنعتك {}|هل طورتك {}",
    },
    Speech {
        code: "he",
        phrases: &[
            (
                Who,
                "מי אתה|מי את|מה אתה|מה את|איך קוראים לך|מה השם שלך|מה שמך|השם שלך|עם מי אני מדבר|עם מי אני מדברת|\
תציג את עצמך|על עצמך|מי זה טיפ|אתה טיפ",
            ),
            (
                Model,
                "איזה מודל אתה|איזה מודל את|באיזה מודל אתה משתמש|על איזה מודל אתה רץ|על איזה מודל אתה מבוסס|מה המודל שלך|\
איזה ai אתה|איזו ai אתה|איזו בינה מלאכותית אתה",
            ),
            (
                Maker,
                "מי יצר אותך|מי בנה אותך|מי עשה אותך|מי פיתח אותך|מי המציא אותך|מי תכנת אותך|מי אימן אותך|מי היוצר שלך|\
איזו חברה יצרה אותך|איזו חברה פיתחה אותך|מאיפה אתה|מאיפה באת",
            ),
            (
                Listening,
                "אתה מקשיב כל הזמן|אתה מקשיב לי כל הזמן|את מקשיבה כל הזמן|את מקשיבה לי כל הזמן|אתה תמיד מקשיב|\
אתה תמיד מקשיב לי|אתה שומע אותי כל הזמן|אתה שומע הכל|אתה מקליט אותי|את מקליטה אותי|אתה מקליט מה שאני אומר|\
המיקרופון תמיד פתוח|המיקרופון פתוח כל הזמן|המיקרופון תמיד דלוק|המיקרופון דלוק כל הזמן",
            ),
            (
                Privacy,
                "מה שאני אומר יוצא מהמק|מה שאני אומר יוצא מהמק הזה|מה שאני אומר יוצא מה mac|מה שאני אומר יוצא מה mac הזה|\
מה שאני אומר יוצא מהמחשב|מה שאני אומר יוצא מהמחשב הזה|מה שאני אומרת יוצא מהמחשב|מה שאני אומרת יוצא מהמחשב הזה|\
מה שאני אומר נשאר במק הזה|מה שאני אומר נשאר ב mac הזה|מה שאני אומר נשאר במחשב|מה שאני אומרת נשאר במחשב|\
המידע שלי יוצא מהמחשב|המידע שלי יוצא מהמק|המידע שלי נשאר במחשב|הכל נשאר במחשב|הכל נשאר במק הזה|לאן הולך המידע שלי|\
המידע שלי בטוח",
            ),
            (
                Skills,
                "מה אתה יכול לעשות|מה אתה יכול לעשות בשבילי|מה אתה יודע לעשות|מה את יכולה לעשות|מה את יכולה לעשות בשבילי|\
מה את יודעת לעשות|איך אתה יכול לעזור|איך אתה יכול לעזור לי|איך את יכולה לעזור לי|במה אתה יכול לעזור|\
במה אתה יכול לעזור לי|במה את יכולה לעזור לי|מה אפשר לבקש ממך",
            ),
        ],
        are: "אתה {}|האם את {}|אתה לא {}|את לא {}|אתה בעצם {}|אני מדבר עם {}|אני מדברת עם {}",
        made: "נוצרת על ידי {}|נבנית על ידי {}|אתה של {}|{} יצרה אותך|{} פיתחה אותך",
    },
];

/// Other assistants, and the companies that make them.
pub const OTHERS: &str = "claude chatgpt gpt siri gemini alexa copilot bard cortana grok bixby perplexity jarvis \
openai anthropic google apple microsoft amazon meta \
קלוד סירי גמיני אלקסה קופיילוט גוגל אנתרופיק צאטגיפיטי גיפיטי אפל כלוד \
كلود سيري جيميناي جيميني أليكسا اليكسا جوجل \
クロード シリ ジェミニ アレクサ チャットgpt グーグル 克劳德 克勞德 谷歌";

/// Families of open models. He may well think with one of them, so he does not deny it.
pub const FAMILIES: &str = "qwen llama mistral deepseek gemma holo venus phi kimi alibaba";

/// What somebody may take him for.
pub const BEINGS: &str = "ai ki ia human person robot bot chatbot machine computer real alive intelligence \
mensch roboter maschine echt person intelligenz humano humana persona maquina real vivo inteligencia pessoa \
humain humaine personne machine vrai intelligence umano umana macchina vero vera reale intelligenza \
אדם אנושי אנושית רובוט בוט מחשב מכונה אמיתי אמיתית בינה תוכנה \
إنسان انسان بشر روبوت حقيقي آلة ذكاء \
人間 人 人工知能 ロボット 機械 本物 真人 机器人 機器人 人工智能 人工智慧 机器 機器 电脑 電腦";

/// Small words that may stand around such a name.
pub const SMALL: &str = "a an the or and really actually just secretly maybe what who something someone else even model language \
chat assistant hey artificial not then ein eine einen oder und wirklich etwa nur nicht kunstliche un una uno o y u ou et e il lo la le \
realmente vraiment davvero mesmo artificial artificielle artificiale um uma asistente assistente de \
או ו באמת בעצם סתם לא בן בת אדם מלאכותית צאט אם מה عن أو فعلا حقا اصطناعي شات の か 或者 还是 還是 と それとも 真的 本当に";

/// Said around a question without changing it.
pub const BEFORE: &str = "hey|hi|hello|ok|okay|so|and|or|but|well|um|uh|oh|wait|please|tip|sorry|by the way|tell me|just tell me|\
can you tell me|could you tell me|do you know|i want to know|actually|now|then|seriously|really|\
hola|oye|y|o|dime|puedes decirme|por favor|entonces|bonjour|salut|dis|dis moi|et|ou|alors|\
hallo|und|oder|also|sag|sag mal|sag mir|bitte|ola|oi|e|me diga|me fala|entao|ciao|dimmi|allora|scusa|\
ねえ|ねぇ|ところで|じゃあ|你好|嘿|请问|請問|告诉我|告訴我|那|مرحبا|قل لي|أخبرني|\
היי|הי|שלום|טיפ|תגיד|תגידי|תגיד לי|תגידי לי|ספר לי|תספר לי|אז|האם|אבל|רגע|סליחה";
pub const AFTER: &str = "tip|please|then|exactly|honestly|be honest|deep down|under the hood|underneath it all|anyway|really|actually|again|right|or what|or who|though|today|\
por favor|exactamente|entonces|en realidad|exactement|au juste|alors|en fait|bitte|eigentlich|denn|genau|\
afinal|exatamente|esattamente|davvero|呢|啊|בכלל|בעצם|באמת|בדיוק|טיפ|בבקשה|إذن|بالضبط";

/// Words that join two questions.
pub const JOINERS: &str = "and or und oder y o et ou e ed plus";
/// The same as a first letter, in front of these words.
pub const JOINED: &str = "מה מי איך האם אתה את איזה ما من ماذا هل كيف";
