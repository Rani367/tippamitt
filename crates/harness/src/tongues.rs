//! Commands that need no model, in ten languages. Phrases are compared after `plain`, so they are written here without
//! capitals, accents or punctuation. `{}` stands for the name of an app, a text or a search.

/// What a phrase means. The tables in `fastpath` say what is done about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    NextTab,
    PreviousTab,
    ScrollDown,
    ScrollUp,
    Top,
    Bottom,
    Minimise,
    FullScreen,
    NewTab,
    NewWindow,
    CloseTab,
    CloseWindow,
    Copy,
    Paste,
    Undo,
    Redo,
    Left,
    Right,
    Fill,
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    NextSong,
    PreviousSong,
    Quit,
}

impl Id {
    /// The same command in the English tables of `fastpath`, which know what to do about it.
    pub fn english(self) -> &'static str {
        match self {
            NextTab => "next tab",
            PreviousTab => "previous tab",
            ScrollDown => "scroll down",
            ScrollUp => "scroll up",
            Top => "go to the top",
            Bottom => "go to the bottom",
            Minimise => "minimise",
            FullScreen => "full screen",
            NewTab => "new tab",
            NewWindow => "new window",
            CloseTab => "close tab",
            CloseWindow => "close window",
            Copy => "copy",
            Paste => "paste",
            Undo => "undo",
            Redo => "redo",
            Left => "window left",
            Right => "window right",
            Fill => "maximise",
            VolumeUp => "volume up",
            VolumeDown => "volume down",
            Mute => "mute",
            PlayPause => "play",
            NextSong => "next song",
            PreviousSong => "previous song",
            Quit => "quit",
        }
    }
}

pub struct Tongue {
    pub code: &'static str,
    /// Politeness around a command. Longest first.
    pub before: &'static [&'static str],
    pub after: &'static [&'static str],
    pub open: &'static [&'static str],
    pub quit: &'static [&'static str],
    /// Only verbs for typing word for word. "Write a mail to Ana" asks for a text that has to be made up.
    pub write: &'static [&'static str],
    pub search: &'static [&'static str],
    /// Words that may stand before the name of an app: "die App Notizen".
    pub articles: &'static [&'static str],
    pub phrases: &'static [(Id, &'static str)],
}

use Id::*;

pub const TONGUES: &[Tongue] = &[
    Tongue {
        code: "es",
        before: &["por favor ", "oye ", "puedes ", "podrias "],
        after: &[" por favor"],
        open: &[
            "abre {}",
            "abrir {}",
            "abreme {}",
            "inicia {}",
            "cambia a {}",
            "ve a {}",
            "muestrame {}",
        ],
        quit: &["cierra la app {}", "sal de {}", "salir de {}"],
        write: &["teclea {}", "dicta {}"],
        search: &[
            "busca en internet {}",
            "busca en la web {}",
            "busca en google {}",
        ],
        articles: &["la aplicacion ", "la app ", "el ", "la "],
        phrases: &[
            (
                NextTab,
                "siguiente pestana|pestana siguiente|ve a la siguiente pestana",
            ),
            (PreviousTab, "pestana anterior|ve a la pestana anterior"),
            (
                ScrollDown,
                "baja|baja un poco|baja mas|desplazate hacia abajo",
            ),
            (
                ScrollUp,
                "sube|sube un poco|sube mas|desplazate hacia arriba",
            ),
            (Top, "ve arriba del todo|ve al principio|sube del todo"),
            (Bottom, "ve abajo del todo|ve al final|baja del todo"),
            (
                Minimise,
                "minimiza|minimiza la ventana|minimiza esta ventana",
            ),
            (
                FullScreen,
                "pantalla completa|ponlo en pantalla completa|sal de pantalla completa",
            ),
            (
                NewTab,
                "nueva pestana|abre una pestana nueva|abre una nueva pestana",
            ),
            (
                NewWindow,
                "nueva ventana|abre una ventana nueva|abre una nueva ventana",
            ),
            (CloseTab, "cierra la pestana|cierra esta pestana"),
            (CloseWindow, "cierra la ventana|cierra esta ventana"),
            (Copy, "copia|copialo|copia eso|copia esto"),
            (Paste, "pega|pegalo|pegalo aqui"),
            (Undo, "deshaz|deshazlo|deshacer"),
            (Redo, "rehaz|rehazlo|rehacer"),
            (
                Left,
                "ventana a la izquierda|pon la ventana a la izquierda|mueve la ventana a la izquierda",
            ),
            (
                Right,
                "ventana a la derecha|pon la ventana a la derecha|mueve la ventana a la derecha",
            ),
            (
                Fill,
                "maximiza|maximiza la ventana|haz la ventana mas grande",
            ),
            (
                VolumeUp,
                "sube el volumen|mas alto|mas fuerte|sube el sonido",
            ),
            (VolumeDown, "baja el volumen|mas bajo|baja el sonido"),
            (Mute, "silencia|silencio|quita el sonido|silencia el sonido"),
            (
                PlayPause,
                "reproduce|pon musica|pausa la musica|para la musica",
            ),
            (
                NextSong,
                "siguiente cancion|cancion siguiente|pasa la cancion",
            ),
            (PreviousSong, "cancion anterior"),
            (Quit, "sal|sal de esta app|cierra esta app"),
        ],
    },
    Tongue {
        code: "fr",
        before: &[
            "s il te plait ",
            "s il vous plait ",
            "tu peux ",
            "peux tu ",
            "pouvez vous ",
        ],
        after: &[" s il te plait", " s il vous plait", " stp"],
        open: &[
            "ouvre {}",
            "ouvrez {}",
            "ouvrir {}",
            "lance {}",
            "va sur {}",
            "passe sur {}",
            "affiche {}",
            "montre moi {}",
        ],
        quit: &[
            "quitte {}",
            "quitter {}",
            "ferme l app {}",
            "ferme l application {}",
        ],
        write: &["tape {}", "dicte {}"],
        search: &[
            "cherche sur internet {}",
            "cherche sur le web {}",
            "recherche sur internet {}",
            "cherche sur google {}",
        ],
        articles: &["l application ", "l app ", "le ", "la ", "les "],
        phrases: &[
            (
                NextTab,
                "onglet suivant|prochain onglet|va a l onglet suivant",
            ),
            (PreviousTab, "onglet precedent|va a l onglet precedent"),
            (
                ScrollDown,
                "descends|descends un peu|fais defiler vers le bas|plus bas",
            ),
            (
                ScrollUp,
                "monte|remonte|remonte un peu|fais defiler vers le haut|plus haut",
            ),
            (Top, "tout en haut|va tout en haut|remonte tout en haut"),
            (Bottom, "tout en bas|va tout en bas|descends tout en bas"),
            (
                Minimise,
                "reduis la fenetre|minimise la fenetre|reduis cette fenetre",
            ),
            (
                FullScreen,
                "plein ecran|mets en plein ecran|quitte le plein ecran",
            ),
            (NewTab, "nouvel onglet|ouvre un nouvel onglet"),
            (NewWindow, "nouvelle fenetre|ouvre une nouvelle fenetre"),
            (CloseTab, "ferme l onglet|ferme cet onglet"),
            (CloseWindow, "ferme la fenetre|ferme cette fenetre"),
            (Copy, "copie|copie ca|copie cela"),
            (Paste, "colle|colle ca|colle ici"),
            (Undo, "annule ca|defais|defais ca|annule la derniere action"),
            (Redo, "refais|refais ca|retablis"),
            (
                Left,
                "fenetre a gauche|mets la fenetre a gauche|deplace la fenetre a gauche",
            ),
            (
                Right,
                "fenetre a droite|mets la fenetre a droite|deplace la fenetre a droite",
            ),
            (Fill, "agrandis la fenetre|maximise|maximise la fenetre"),
            (
                VolumeUp,
                "monte le son|plus fort|augmente le volume|monte le volume",
            ),
            (VolumeDown, "baisse le son|moins fort|baisse le volume"),
            (Mute, "coupe le son|muet|remets le son"),
            (
                PlayPause,
                "lecture|mets de la musique|mets la musique en pause|pause la musique",
            ),
            (
                NextSong,
                "chanson suivante|morceau suivant|passe cette chanson",
            ),
            (PreviousSong, "chanson precedente|morceau precedent"),
            (Quit, "quitte|quitte cette app|quitte l application"),
        ],
    },
    Tongue {
        code: "de",
        before: &["bitte ", "kannst du bitte ", "kannst du ", "konntest du "],
        after: &[" bitte", " mal", " mal bitte"],
        open: &[
            "offne {}",
            "offne mal {}",
            "mach {} auf",
            "starte {}",
            "wechsel zu {}",
            "wechsle zu {}",
            "geh zu {}",
            "gehe zu {}",
            "zeig mir {}",
            "{} offnen",
            "{} starten",
        ],
        quit: &["beende {}", "schliess die app {}", "{} beenden"],
        write: &["tippe {}", "tipp {}", "diktiere {}"],
        search: &[
            "such im internet nach {}",
            "suche im internet nach {}",
            "such im web nach {}",
            "google nach {}",
            "google {}",
        ],
        articles: &[
            "bitte mal ",
            "bitte ",
            "mal ",
            "die app ",
            "das programm ",
            "die ",
            "das ",
            "den ",
        ],
        phrases: &[
            (NextTab, "nachster tab|nachsten tab|geh zum nachsten tab"),
            (
                PreviousTab,
                "vorheriger tab|vorherigen tab|letzter tab|geh zum vorherigen tab",
            ),
            (
                ScrollDown,
                "scroll runter|scrolle runter|nach unten scrollen|weiter runter|scroll nach unten",
            ),
            (
                ScrollUp,
                "scroll hoch|scrolle hoch|nach oben scrollen|weiter hoch|scroll nach oben",
            ),
            (
                Top,
                "ganz nach oben|geh ganz nach oben|scroll ganz nach oben",
            ),
            (
                Bottom,
                "ganz nach unten|geh ganz nach unten|scroll ganz nach unten",
            ),
            (
                Minimise,
                "minimieren|fenster minimieren|minimier das fenster|minimiere das fenster",
            ),
            (
                FullScreen,
                "vollbild|vollbild an|vollbild aus|mach vollbild|vollbild beenden",
            ),
            (
                NewTab,
                "neuer tab|neuen tab offnen|offne einen neuen tab|mach einen neuen tab auf",
            ),
            (
                NewWindow,
                "neues fenster|neues fenster offnen|offne ein neues fenster",
            ),
            (
                CloseTab,
                "tab schliessen|schliess den tab|schliesse den tab|mach den tab zu",
            ),
            (
                CloseWindow,
                "fenster schliessen|schliess das fenster|schliesse das fenster|mach das fenster zu",
            ),
            (Copy, "kopieren|kopier das|kopiere das"),
            (
                Paste,
                "einfugen|einsetzen|fug das ein|fuge das ein|fug es ein",
            ),
            (
                Undo,
                "ruckgangig|mach das ruckgangig|mach es ruckgangig|widerrufen",
            ),
            (Redo, "wiederholen|wiederherstellen|mach das nochmal"),
            (
                Left,
                "fenster nach links|fenster links|schieb das fenster nach links",
            ),
            (
                Right,
                "fenster nach rechts|fenster rechts|schieb das fenster nach rechts",
            ),
            (
                Fill,
                "fenster maximieren|maximieren|mach das fenster grosser|maximier das fenster",
            ),
            (
                VolumeUp,
                "lauter|mach lauter|mach es lauter|mach mal lauter",
            ),
            (
                VolumeDown,
                "leiser|mach leiser|mach es leiser|mach mal leiser",
            ),
            (
                Mute,
                "stumm|stumm schalten|ton aus|ton an|schalte den ton aus",
            ),
            (
                PlayPause,
                "wiedergabe|musik abspielen|spiel musik|musik anhalten|musik pause",
            ),
            (
                NextSong,
                "nachstes lied|nachster song|nachster titel|uberspring das lied",
            ),
            (
                PreviousSong,
                "vorheriges lied|vorheriger song|letztes lied|vorheriger titel",
            ),
            (Quit, "beenden|app beenden|beende die app|beende diese app"),
        ],
    },
    Tongue {
        code: "pt",
        before: &["por favor ", "podes ", "voce pode ", "pode "],
        after: &[" por favor", " se faz favor"],
        open: &[
            "abre {}",
            "abra {}",
            "abrir {}",
            "inicia {}",
            "vai para {}",
            "muda para {}",
            "mostra me {}",
            "mostre {}",
        ],
        quit: &["encerra {}", "encerrar {}", "sai do {}", "sair do {}"],
        write: &["digita {}", "digite {}"],
        search: &[
            "pesquisa na internet {}",
            "pesquisa na web {}",
            "procura na internet {}",
            "pesquise na internet {}",
        ],
        articles: &["o aplicativo ", "a aplicacao ", "o app ", "o ", "a "],
        phrases: &[
            (
                NextTab,
                "proxima aba|proximo separador|aba seguinte|vai para a proxima aba",
            ),
            (PreviousTab, "aba anterior|separador anterior"),
            (
                ScrollDown,
                "desce|desce um pouco|role para baixo|rola para baixo",
            ),
            (ScrollUp, "sobe|sobe um pouco|role para cima|rola para cima"),
            (Top, "vai para o topo|vai para o inicio"),
            (Bottom, "vai para o fim|vai para o final"),
            (Minimise, "minimiza|minimiza a janela|minimize a janela"),
            (
                FullScreen,
                "tela cheia|ecra inteiro|ecra completo|sai da tela cheia",
            ),
            (
                NewTab,
                "nova aba|abre uma nova aba|novo separador|abra uma nova aba",
            ),
            (
                NewWindow,
                "nova janela|abre uma nova janela|abra uma nova janela",
            ),
            (
                CloseTab,
                "fecha a aba|feche a aba|fecha o separador|fecha esta aba",
            ),
            (
                CloseWindow,
                "fecha a janela|feche a janela|fecha esta janela",
            ),
            (Copy, "copia|copia isso|copie isso|copia isto"),
            (Paste, "cola|cola aqui|cole aqui|cola isso"),
            (Undo, "desfaz|desfaz isso|desfazer|desfaca"),
            (Redo, "refaz|refaz isso|refazer"),
            (
                Left,
                "janela para a esquerda|janela a esquerda|poe a janela a esquerda",
            ),
            (
                Right,
                "janela para a direita|janela a direita|poe a janela a direita",
            ),
            (Fill, "maximiza|maximiza a janela|maximize a janela"),
            (
                VolumeUp,
                "aumenta o volume|aumente o volume|mais alto|aumenta o som",
            ),
            (
                VolumeDown,
                "baixa o volume|abaixa o volume|mais baixo|baixa o som",
            ),
            (Mute, "sem som|tira o som|silencia"),
            (PlayPause, "toca musica|toca|pausa a musica|pause a musica"),
            (NextSong, "proxima musica|musica seguinte|passa a musica"),
            (PreviousSong, "musica anterior"),
            (Quit, "encerra|sai deste app|encerra esta app"),
        ],
    },
    Tongue {
        code: "it",
        before: &["per favore ", "puoi ", "potresti "],
        after: &[" per favore", " per piacere"],
        open: &[
            "apri {}",
            "aprimi {}",
            "avvia {}",
            "passa a {}",
            "vai a {}",
            "vai su {}",
            "mostrami {}",
        ],
        quit: &["esci da {}", "chiudi l app {}"],
        write: &["digita {}", "detta {}"],
        search: &[
            "cerca su internet {}",
            "cerca sul web {}",
            "cerca in rete {}",
            "cerca su google {}",
        ],
        articles: &["l applicazione ", "l app ", "il ", "la ", "le "],
        phrases: &[
            (
                NextTab,
                "prossima scheda|scheda successiva|vai alla prossima scheda",
            ),
            (PreviousTab, "scheda precedente|vai alla scheda precedente"),
            (ScrollDown, "scorri in basso|scorri giu|vai giu|scendi"),
            (ScrollUp, "scorri in alto|scorri su|vai su|sali"),
            (Top, "vai all inizio|vai in cima"),
            (Bottom, "vai alla fine|vai in fondo"),
            (Minimise, "minimizza|riduci a icona|minimizza la finestra"),
            (
                FullScreen,
                "schermo intero|metti a schermo intero|tutto schermo|esci da schermo intero",
            ),
            (NewTab, "nuova scheda|apri una nuova scheda"),
            (NewWindow, "nuova finestra|apri una nuova finestra"),
            (
                CloseTab,
                "chiudi la scheda|chiudi questa scheda|chiudi scheda",
            ),
            (
                CloseWindow,
                "chiudi la finestra|chiudi questa finestra|chiudi finestra",
            ),
            (Copy, "copia|copialo|copia questo"),
            (Paste, "incolla|incollalo|incolla qui"),
            (Undo, "annulla l ultima azione|disfa"),
            (Redo, "ripristina|rifai"),
            (
                Left,
                "finestra a sinistra|metti la finestra a sinistra|sposta la finestra a sinistra",
            ),
            (
                Right,
                "finestra a destra|metti la finestra a destra|sposta la finestra a destra",
            ),
            (
                Fill,
                "ingrandisci la finestra|massimizza|massimizza la finestra",
            ),
            (VolumeUp, "alza il volume|piu forte|alza la musica"),
            (VolumeDown, "abbassa il volume|piu piano|abbassa la musica"),
            (Mute, "muto|togli l audio|disattiva l audio|silenzia"),
            (
                PlayPause,
                "riproduci|metti la musica|metti in pausa la musica",
            ),
            (
                NextSong,
                "prossima canzone|canzone successiva|brano successivo|salta questa canzone",
            ),
            (PreviousSong, "canzone precedente|brano precedente"),
            (Quit, "esci|esci da questa app|chiudi questa app"),
        ],
    },
    Tongue {
        code: "ja",
        before: &[],
        after: &[
            "お願いします",
            "お願い",
            "ください",
            "下さい",
            "くれる",
            "もらえる",
            "ね",
        ],
        open: &[
            "{}を開いて",
            "{}開いて",
            "{}をひらいて",
            "{}を起動して",
            "{}に切り替えて",
            "{}を立ち上げて",
            "{}を見せて",
            "{}を開く",
        ],
        quit: &["{}を終了して", "{}を終了"],
        write: &["{}と入力して", "{}って入力して"],
        search: &[
            "{}をネットで検索して",
            "{}をウェブで検索して",
            "{}をググって",
            "ネットで{}を検索して",
            "ウェブで{}を検索して",
        ],
        articles: &[],
        phrases: &[
            (NextTab, "次のタブ|次のタブへ|次のタブに移動して"),
            (PreviousTab, "前のタブ|前のタブへ|前のタブに移動して"),
            (
                ScrollDown,
                "下にスクロール|下にスクロールして|もっと下|スクロールダウン",
            ),
            (
                ScrollUp,
                "上にスクロール|上にスクロールして|もっと上|スクロールアップ",
            ),
            (Top, "一番上へ|一番上に行って|一番上まで戻って|先頭へ"),
            (Bottom, "一番下へ|一番下に行って|一番下まで行って|末尾へ"),
            (
                Minimise,
                "最小化|最小化して|ウインドウを最小化して|ウィンドウを最小化して",
            ),
            (
                FullScreen,
                "全画面|全画面にして|フルスクリーン|フルスクリーンにして|全画面を解除して",
            ),
            (NewTab, "新しいタブ|新しいタブを開いて|新規タブ"),
            (
                NewWindow,
                "新しいウインドウ|新しいウィンドウ|新しいウインドウを開いて|新しいウィンドウを開いて",
            ),
            (CloseTab, "タブを閉じて|このタブを閉じて"),
            (
                CloseWindow,
                "ウインドウを閉じて|ウィンドウを閉じて|このウインドウを閉じて|このウィンドウを閉じて",
            ),
            (Copy, "コピー|コピーして|これをコピーして"),
            (Paste, "ペースト|ペーストして|貼り付けて|ここに貼り付けて"),
            (Undo, "元に戻して|取り消して|アンドゥ"),
            (Redo, "やり直して|やり直し"),
            (
                Left,
                "ウインドウを左に|ウィンドウを左に|ウインドウを左にして|ウィンドウを左にして",
            ),
            (
                Right,
                "ウインドウを右に|ウィンドウを右に|ウインドウを右にして|ウィンドウを右にして",
            ),
            (
                Fill,
                "最大化|最大化して|ウインドウを大きくして|ウィンドウを大きくして",
            ),
            (
                VolumeUp,
                "音量を上げて|音を大きくして|もう少し音を大きくして|もっと大きく|ボリュームを上げて",
            ),
            (
                VolumeDown,
                "音量を下げて|音を小さくして|もっと小さく|ボリュームを下げて",
            ),
            (Mute, "ミュート|ミュートして|消音|音を消して"),
            (
                PlayPause,
                "再生|再生して|音楽をかけて|音楽を止めて|一時停止",
            ),
            (NextSong, "次の曲|次の曲へ|次の曲にして|曲を飛ばして"),
            (PreviousSong, "前の曲|前の曲へ|前の曲にして"),
            (Quit, "終了|終了して|このアプリを終了して"),
        ],
    },
    Tongue {
        code: "zh",
        before: &["请帮我", "麻烦你", "帮我", "请", "請幫我", "幫我", "請"],
        after: &["谢谢", "吧", "一下", "謝謝"],
        open: &[
            "打开{}",
            "打開{}",
            "启动{}",
            "啟動{}",
            "切换到{}",
            "切換到{}",
            "把{}打开",
            "把{}打開",
        ],
        quit: &["退出{}", "关掉{}应用", "結束{}"],
        write: &["输入{}", "輸入{}", "打字{}"],
        search: &[
            "上网搜索{}",
            "上网搜{}",
            "在网上搜索{}",
            "在网上搜{}",
            "上網搜尋{}",
            "在網上搜尋{}",
            "谷歌搜索{}",
        ],
        articles: &[],
        phrases: &[
            (
                NextTab,
                "下一个标签页|下一个标签|下一個分頁|切换到下一个标签页",
            ),
            (PreviousTab, "上一个标签页|上一个标签|上一個分頁"),
            (
                ScrollDown,
                "往下滚动|向下滚动|往下翻|往下拉|向下捲動|往下滑",
            ),
            (ScrollUp, "往上滚动|向上滚动|往上翻|往上拉|向上捲動|往上滑"),
            (Top, "回到顶部|到最上面|滚动到顶部|回到頂端"),
            (Bottom, "到底部|到最下面|滚动到底部|到最底部"),
            (Minimise, "最小化|最小化窗口|把窗口最小化|最小化視窗"),
            (FullScreen, "全屏|全屏显示|退出全屏|全螢幕|退出全螢幕"),
            (NewTab, "新标签页|打开新标签页|新建标签页|新分頁|打開新分頁"),
            (NewWindow, "新窗口|打开新窗口|新建窗口|新視窗|打開新視窗"),
            (CloseTab, "关闭标签页|关掉标签页|关闭这个标签页|關閉分頁"),
            (CloseWindow, "关闭窗口|关掉窗口|关闭这个窗口|關閉視窗"),
            (Copy, "复制|复制这个|複製|拷贝"),
            (Paste, "粘贴|粘贴到这里|貼上"),
            (Undo, "撤销|撤回|還原"),
            (Redo, "重做|恢复"),
            (Left, "窗口靠左|把窗口放到左边|視窗靠左"),
            (Right, "窗口靠右|把窗口放到右边|視窗靠右"),
            (Fill, "最大化|最大化窗口|把窗口放大|放大視窗"),
            (
                VolumeUp,
                "大声一点|音量调大|调高音量|声音大一点|大聲一點|音量調大",
            ),
            (
                VolumeDown,
                "小声一点|音量调小|调低音量|声音小一点|小聲一點|音量調小",
            ),
            (Mute, "静音|取消静音|靜音|取消靜音"),
            (PlayPause, "播放|播放音乐|暂停音乐|播放音樂|暫停音樂"),
            (NextSong, "下一首|下一首歌|切歌"),
            (PreviousSong, "上一首|上一首歌"),
            (Quit, "退出|退出这个应用|關閉這個應用程式"),
        ],
    },
    Tongue {
        code: "ar",
        before: &["من فضلك ", "لو سمحت ", "ممكن "],
        after: &[" من فضلك", " لو سمحت"],
        open: &[
            "افتح {}",
            "افتحي {}",
            "شغل {}",
            "انتقل إلى {}",
            "اذهب إلى {}",
            "أظهر {}",
        ],
        quit: &["أغلق تطبيق {}", "أنه {}"],
        write: &["اطبع النص {}"],
        search: &[
            "ابحث في الإنترنت عن {}",
            "ابحث على الإنترنت عن {}",
            "ابحث في الويب عن {}",
            "ابحث في جوجل عن {}",
        ],
        articles: &["تطبيق ", "برنامج "],
        phrases: &[
            (
                NextTab,
                "التبويب التالي|علامة التبويب التالية|انتقل إلى التبويب التالي",
            ),
            (PreviousTab, "التبويب السابق|علامة التبويب السابقة"),
            (ScrollDown, "انزل|انزل قليلا|مرر لأسفل|مرر للأسفل"),
            (ScrollUp, "اصعد|اصعد قليلا|مرر لأعلى|مرر للأعلى"),
            (Top, "اذهب إلى الأعلى|إلى أعلى الصفحة|اذهب إلى البداية"),
            (Bottom, "اذهب إلى الأسفل|إلى أسفل الصفحة|اذهب إلى النهاية"),
            (Minimise, "صغر النافذة|تصغير النافذة|تصغير"),
            (FullScreen, "ملء الشاشة|شاشة كاملة|اخرج من ملء الشاشة"),
            (NewTab, "تبويب جديد|افتح تبويبا جديدا|علامة تبويب جديدة"),
            (NewWindow, "نافذة جديدة|افتح نافذة جديدة"),
            (CloseTab, "أغلق التبويب|أغلق هذا التبويب"),
            (CloseWindow, "أغلق النافذة|أغلق هذه النافذة"),
            (Copy, "انسخ|انسخ هذا|نسخ"),
            (Paste, "الصق|الصق هنا|لصق"),
            (Undo, "تراجع|تراجع عن ذلك"),
            (Redo, "أعد التنفيذ|إعادة التنفيذ"),
            (Left, "النافذة إلى اليسار|ضع النافذة على اليسار"),
            (Right, "النافذة إلى اليمين|ضع النافذة على اليمين"),
            (Fill, "كبر النافذة|تكبير النافذة"),
            (VolumeUp, "ارفع الصوت|زد الصوت|أعلى صوتا"),
            (VolumeDown, "اخفض الصوت|خفض الصوت|وطي الصوت"),
            (Mute, "اكتم الصوت|كتم الصوت|ألغ كتم الصوت"),
            (PlayPause, "شغل الموسيقى|أوقف الموسيقى مؤقتا|أوقف الموسيقى"),
            (NextSong, "الأغنية التالية|تخط الأغنية"),
            (PreviousSong, "الأغنية السابقة"),
            (Quit, "أغلق التطبيق|أغلق هذا التطبيق|إنهاء التطبيق"),
        ],
    },
    Tongue {
        code: "he",
        before: &["בבקשה ", "אפשר ", "את יכולה ", "אתה יכול "],
        after: &[" בבקשה"],
        open: &[
            "תפתח את {}",
            "תפתחי את {}",
            "פתח את {}",
            "פתחי את {}",
            "לפתוח את {}",
            "תפתח {}",
            "תפתחי {}",
            "פתח {}",
            "פתחי {}",
            "תפעיל את {}",
            "תעבור ל{}",
            "עבור ל{}",
            "לך ל{}",
            "תראה לי את {}",
        ],
        quit: &["תצא מ{}", "צא מ{}", "תסגור את האפליקציה {}"],
        write: &["תקליד {}", "הקלד {}", "תקלידי {}"],
        search: &[
            "תחפש באינטרנט {}",
            "חפש באינטרנט {}",
            "תחפש בגוגל {}",
            "חפש בגוגל {}",
            "תחפשי בגוגל {}",
            "תגגל {}",
        ],
        articles: &["האפליקציה ", "אפליקציית ", "התוכנה "],
        phrases: &[
            (
                NextTab,
                "הטאב הבא|לשונית הבאה|הלשונית הבאה|הכרטיסייה הבאה|תעבור לטאב הבא",
            ),
            (PreviousTab, "הטאב הקודם|הלשונית הקודמת|הכרטיסייה הקודמת"),
            (
                ScrollDown,
                "גלול למטה|תגלול למטה|תגלגל למטה|רד למטה|תרד למטה|עוד למטה",
            ),
            (
                ScrollUp,
                "גלול למעלה|תגלול למעלה|תגלגל למעלה|תעלה למעלה|עוד למעלה",
            ),
            (Top, "לראש הדף|תעלה לראש הדף|גלול לראש הדף|תחזור להתחלה"),
            (Bottom, "לתחתית הדף|תרד לתחתית הדף|גלול לתחתית הדף|לסוף הדף"),
            (Minimise, "מזער|תמזער|מזער את החלון|תמזער את החלון"),
            (
                FullScreen,
                "מסך מלא|תעבור למסך מלא|צא ממסך מלא|תצא ממסך מלא",
            ),
            (
                NewTab,
                "טאב חדש|לשונית חדשה|כרטיסייה חדשה|תפתח טאב חדש|פתח לשונית חדשה",
            ),
            (NewWindow, "חלון חדש|תפתח חלון חדש|פתח חלון חדש"),
            (
                CloseTab,
                "סגור את הטאב|תסגור את הטאב|תסגור את הלשונית|סגור את הלשונית",
            ),
            (CloseWindow, "סגור את החלון|תסגור את החלון|תסגרי את החלון"),
            (Copy, "העתק|תעתיק|תעתיק את זה|העתק את זה"),
            (Paste, "הדבק|תדביק|תדביק את זה|תדביק פה|תדביק כאן"),
            (Undo, "בטל פעולה אחרונה|תבטל את הפעולה האחרונה|תחזיר אחורה"),
            (Redo, "בצע שוב|תעשה את זה שוב"),
            (Left, "חלון לשמאל|תזיז את החלון שמאלה|שים את החלון בצד שמאל"),
            (
                Right,
                "חלון לימין|תזיז את החלון ימינה|שים את החלון בצד ימין",
            ),
            (Fill, "הגדל את החלון|תגדיל את החלון|חלון מלא"),
            (
                VolumeUp,
                "תגביר|תגביר את הווליום|הגבר|תגביר קצת|יותר חזק|תגבירי",
            ),
            (
                VolumeDown,
                "תנמיך|תנמיך את הווליום|הנמך|תנמיך קצת|יותר חלש|תנמיכי",
            ),
            (Mute, "השתק|תשתיק|השתק את הקול|בטל השתקה"),
            (
                PlayPause,
                "נגן|תנגן מוזיקה|תשים מוזיקה|תעצור את המוזיקה|עצור את המוזיקה",
            ),
            (NextSong, "השיר הבא|תעבור לשיר הבא|דלג על השיר"),
            (PreviousSong, "השיר הקודם|תחזור לשיר הקודם"),
            (Quit, "צא מהאפליקציה|תצא מהאפליקציה|תסגור את האפליקציה"),
        ],
    },
];

/// Safari and Chrome are written in Latin letters in every language, and so macOS has no other names for them. People and
/// recognisers write them in their own letters. The names are `plain`, on both sides.
const IN_LATIN: &[(&str, &str)] = &[
    (
        "safari",
        "ספארי|סאפארי|سفاري|サファリ|safari浏览器|safari瀏覽器",
    ),
    (
        "chrome",
        "כרום|גוגל כרום|كروم|جوجل كروم|غوغل كروم|クローム|グーグルクローム|グーグル クローム|谷歌浏览器|谷歌瀏覽器|chrome浏览器|chrome瀏覽器",
    ),
];

/// The usual name of an app that is written in other letters.
pub fn in_latin(name: &str) -> Option<&'static str> {
    let is_it = |(_, all): &&(&str, &str)| all.split('|').any(|n| n == name);
    IN_LATIN.iter().find(is_it).map(|(latin, _)| *latin)
}

/// The tables for the person's languages, given as `he-IL` or `he`, in their order.
pub fn of<'a>(languages: &'a [String]) -> impl Iterator<Item = &'static Tongue> + 'a {
    languages.iter().filter_map(|l| {
        let code = l.split(['-', '_']).next().unwrap_or_default();
        TONGUES.iter().find(|t| t.code == code)
    })
}

/// What a clause asks for in this language. Text keeps its form: only the frame around it is compared loosely.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Id(Id),
    Open(String),
    Quit(String),
    Write(String),
    Search(String),
}

/// Words as they are compared, and where each byte of them was in the original.
struct Folded {
    text: String,
    at: Vec<usize>,
}

fn fold(s: &str, plain: impl Fn(char) -> Option<char>) -> Folded {
    let mut f = Folded {
        text: String::new(),
        at: Vec::new(),
    };
    let mut gap = false;
    for (i, c) in s.char_indices() {
        match plain(c) {
            Some(c) => {
                if gap && !f.text.is_empty() {
                    f.text.push(' ');
                    f.at.push(i);
                }
                gap = false;
                // The only letter that is compared as two.
                let letters: &[char] = if c == 'ß' { &['s', 's'] } else { &[c] };
                for c in letters {
                    f.text.push(*c);
                    f.at.extend(std::iter::repeat_n(i, c.len_utf8()));
                }
            }
            None => gap = true,
        }
    }
    f.at.push(s.trim_end().len());
    f
}

impl Tongue {
    pub fn read(
        &self,
        words: &str,
        plain: impl Fn(char) -> Option<char> + std::marker::Copy,
    ) -> Option<Said> {
        let f = fold(words, plain);
        let (mut from, mut to) = (0, f.text.len());
        while let Some(p) = self
            .before
            .iter()
            .find(|p| f.text[from..to].starts_with(**p))
        {
            from += p.len();
        }
        while let Some(p) = self.after.iter().find(|p| f.text[from..to].ends_with(**p)) {
            to -= p.len();
        }
        let is_dense = self.code == "ja" || self.code == "zh";
        // Recognisers put a space or a comma into Japanese and Chinese here and there.
        let clause = f.text[from..to].trim();
        let joined = if is_dense {
            clause.replace(' ', "")
        } else {
            clause.to_string()
        };
        let same = |p: &str| p == joined;
        if let Some((id, _)) = self
            .phrases
            .iter()
            .find(|(_, all)| all.split('|').any(same))
        {
            return Some(Said::Id(*id));
        }
        let from = from + (f.text[from..to].len() - f.text[from..to].trim_start().len());
        let slot = |frames: &[&str], is_text: bool| -> Option<String> {
            // The longest frame that fits says the most.
            let fits = frames.iter().filter_map(|frame| {
                let (head, tail) = frame.split_once("{}")?;
                let rest = clause.strip_prefix(head)?.strip_suffix(tail)?;
                (!rest.trim().is_empty()).then_some((frame.len(), head.len(), tail.len()))
            });
            let (_, head, tail) = fits.max()?;
            let (a, b) = (from + head, from + clause.len() - tail);
            let end = if tail == 0 && to == f.text.len() {
                f.at[f.text.len()]
            } else {
                f.at[b]
            };
            let before = &words[..f.at[a]];
            let begin = if is_text {
                before.trim_end_matches(['¿', '¡']).len()
            } else {
                before.len()
            };
            let text = words[begin..end].trim();
            let text = text.trim_end_matches([',', '،', '、', '，', ' ']);
            let text = if is_text {
                crate::fastpath::without_full_stop(text)
            } else if tail == 0 {
                text.trim_end_matches(['.', '!', '?', '؟', '。', '！', '？'])
            } else {
                text
            };
            Some(
                text.trim_matches(['「', '」', '“', '”', '"', ' '])
                    .to_string(),
            )
        };
        // Searching before writing and opening, because its frames are the most particular.
        slot(self.search, false)
            .map(Said::Search)
            .or_else(|| slot(self.write, true).map(Said::Write))
            .or_else(|| slot(self.quit, false).map(|s| Said::Quit(self.bare(&s, plain))))
            .or_else(|| slot(self.open, false).map(|s| Said::Open(self.bare(&s, plain))))
    }

    /// The name of an app without what stands before it.
    fn bare(&self, name: &str, plain: impl Fn(char) -> Option<char>) -> String {
        let f = fold(name, plain);
        let skip = self.articles.iter().find(|a| f.text.starts_with(**a));
        skip.map_or(name, |a| &name[f.at[a.len()]..]).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn plain(c: char) -> Option<char> {
        crate::fastpath::plain_char(c)
    }
    fn read(code: &str, words: &str) -> Option<Said> {
        TONGUES
            .iter()
            .find(|t| t.code == code)
            .unwrap()
            .read(words, plain)
    }

    #[test]
    fn every_language_has_every_command_and_no_phrase_has_two_meanings() {
        for t in TONGUES {
            let mut seen: HashMap<&str, Id> = HashMap::new();
            for (id, all) in t.phrases {
                for p in all.split('|') {
                    let folded = fold(p, plain).text;
                    assert_eq!(folded, p, "{} is not written the way it is compared", p);
                    assert!(
                        seen.insert(p, *id).is_none_or(|old| old == *id),
                        "{}: {p}",
                        t.code
                    );
                    assert!(
                        crate::fastpath::control(p).is_none(),
                        "{}: {p} stops or pauses",
                        t.code
                    );
                }
            }
            assert_eq!(
                t.phrases
                    .iter()
                    .map(|(id, _)| id)
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
                26,
                "{}",
                t.code
            );
            for f in [t.open, t.quit, t.write, t.search].concat() {
                assert_eq!(
                    fold(&f.replace("{}", "x"), plain).text,
                    f.replace("{}", "x"),
                    "{}: {f}",
                    t.code
                );
            }
        }
    }

    #[test]
    fn people_say_it_like_this() {
        let open = |s: &str| Some(Said::Open(s.into()));
        let write = |s: &str| Some(Said::Write(s.into()));
        let search = |s: &str| Some(Said::Search(s.into()));
        for (code, words, expected) in [
            ("es", "Abre Safari, por favor.", open("Safari")),
            ("es", "¿Puedes abrir la app Notas?", open("Notas")),
            ("es", "Sube el volumen", Some(Said::Id(VolumeUp))),
            ("es", "Siguiente pestaña.", Some(Said::Id(NextTab))),
            (
                "es",
                "Busca en internet vuelos a París",
                search("vuelos a París"),
            ),
            (
                "fr",
                "Ouvre l’application Mail, s’il te plaît",
                open("Mail"),
            ),
            ("fr", "Baisse le son !", Some(Said::Id(VolumeDown))),
            ("fr", "Tape À bientôt, Zoé !", write("À bientôt, Zoé !")),
            ("es", "Teclea ¿vienes hoy?", write("¿vienes hoy?")),
            ("de", "Tippe Bis morgen.", write("Bis morgen")),
            ("de", "Öffne bitte Safari", open("Safari")),
            ("de", "Mach Safari auf", open("Safari")),
            ("de", "Öffne die App Notizen.", open("Notizen")),
            ("de", "Mach mal lauter", Some(Said::Id(VolumeUp))),
            ("de", "Schließ den Tab, bitte", Some(Said::Id(CloseTab))),
            (
                "de",
                "Suche im Internet nach Zügen, die morgen fahren",
                search("Zügen, die morgen fahren"),
            ),
            ("pt", "Abra o Safari por favor", open("Safari")),
            ("pt", "Próxima música", Some(Said::Id(NextSong))),
            ("it", "Apri il Finder", open("Finder")),
            ("it", "Alza il volume, per favore", Some(Said::Id(VolumeUp))),
            ("it", "Più forte!", Some(Said::Id(VolumeUp))),
            ("ja", "Safariを開いてください。", open("Safari")),
            ("ja", "メモを開いて", open("メモ")),
            ("ja", "音量を上げて", Some(Said::Id(VolumeUp))),
            ("ja", "もう少し音を大きくして", Some(Said::Id(VolumeUp))),
            ("ja", "「こんにちは」と入力して", write("こんにちは")),
            ("ja", "京都の天気をネットで検索して", search("京都の天気")),
            ("zh", "请帮我打开备忘录", open("备忘录")),
            ("zh", "把Safari打开", open("Safari")),
            ("zh", "声音大一点。", Some(Said::Id(VolumeUp))),
            ("zh", "上网搜索北京天气", search("北京天气")),
            ("ar", "افتح تطبيق الملاحظات من فضلك", open("الملاحظات")),
            ("ar", "ارفع الصوت", Some(Said::Id(VolumeUp))),
            (
                "ar",
                "ابحث في الإنترنت عن رحلات إلى باريس",
                search("رحلات إلى باريس"),
            ),
            ("he", "תפתח את ספארי, בבקשה", open("ספארי")),
            ("he", "פתח פתקים", open("פתקים")),
            ("he", "אפשר לפתוח את פתקים?", open("פתקים")),
            ("he", "תגביר קצת", Some(Said::Id(VolumeUp))),
            ("he", "תסגור את החלון.", Some(Said::Id(CloseWindow))),
            ("he", "תחפש בגוגל טיסות לפריז", search("טיסות לפריז")),
            ("he", "תקליד שלום, מה נשמע?", write("שלום, מה נשמע?")),
        ] {
            assert_eq!(read(code, words), expected, "{code}: {words}");
        }
    }

    #[test]
    fn a_text_that_has_to_be_made_up_is_not_typed_word_for_word() {
        for (code, words) in [
            ("es", "escribe un correo a Ana"),
            ("fr", "Écris un poème sur la mer"),
            ("de", "Schreib eine kurze Geschichte in dieses Dokument"),
            ("de", "Schreibe Dana, dass ich später komme"),
            ("pt", "Escreve um email à Ana"),
            ("it", "Scrivi una mail a Sam"),
            ("ja", "ペンギンの物語と書いて"),
            ("ar", "اكتب رسالة"),
        ] {
            assert_eq!(read(code, words), None, "{code}: {words}");
        }
    }

    #[test]
    fn anything_else_goes_to_the_model() {
        for (code, words) in [
            ("es", "copia el título y pégalo abajo"),
            ("es", "sube el archivo a Drive"),
            ("fr", "monte la réunion à jeudi"),
            ("de", "lauter Fehler in der Datei"),
            ("de", "kopier das in eine Mail"),
            ("it", "esci e salva"),
            ("ja", "次の曲をリストに追加して"),
            ("zh", "下一首歌叫什么"),
            ("ar", "انسخ العنوان والصقه"),
            ("he", "תעתיק את הכותרת ותדביק למטה"),
        ] {
            let said = read(code, words);
            assert!(
                !matches!(said, Some(Said::Id(_))),
                "{code}: {words} {said:?}"
            );
        }
    }
}
