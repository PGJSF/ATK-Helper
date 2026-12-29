use crate::config::{AppConfig, Language, battery_color_rgb, set_autostart_enabled};
use crate::hid::{DEFAULT_DPI_COLORS, MouseSettingCommand, MouseStatus};
use crate::icon::{RenderedIcon, render_icon_rgba};
use crate::tray::{TrayEvent, TrayHandle};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Layout, Margin, Order, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, ViewportCommand,
};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

pub const POPUP_WIDTH: f32 = 368.0;
pub const POPUP_HEIGHT: f32 = 624.0;

const POLLING_RATES: &[(u16, &str)] = &[
    (125, "125"),
    (250, "250"),
    (500, "500"),
    (1000, "1K"),
    (2000, "2K"),
    (4000, "4K"),
    (8000, "8K"),
];

const SLEEP_OPTIONS: &[u16] = &[30, 60, 120, 300, 600, 0];

const BG_PANEL: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1B);
const BG_BATTERY: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
const BG_TRACK: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
const BG_WIDGET: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
const BG_WIDGET_HOVER: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);
const BORDER_PANEL: Color32 = Color32::from_rgb(0x3F, 0x3F, 0x3F);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
const BORDER_WIDGET: Color32 = Color32::from_rgb(0x46, 0x46, 0x46);
const SEPARATOR_COLOR: Color32 = Color32::from_rgb(0x2F, 0x2F, 0x2F);
const ACCENT_FILL: Color32 = Color32::from_rgb(0x00, 0x5C, 0x99);
const ACCENT_BORDER: Color32 = Color32::from_rgb(0x2B, 0x88, 0xC9);
const DPI_ACTIVE_BG: Color32 = Color32::from_rgb(0x23, 0x33, 0x44);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xE6);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x9E, 0x9E, 0x9E);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x8C, 0x8C, 0x8C);
const APPLIED_GREEN: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);

#[derive(Debug, Clone)]
pub enum WorkerCmd {
    RefreshNow,
    ApplyMouseSetting(MouseSettingCommand),
    ConfigChanged,
    Shutdown,
}

pub struct SharedState {
    pub config: AppConfig,
    pub mouse: MouseStatus,
    pub autostart: bool,
    pub icon: RenderedIcon,
    pub icon_version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Mouse,
    Advanced,
    App,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorTarget {
    Dpi(usize),
}

impl ColorTarget {
    fn id_num(self) -> u8 {
        match self {
            ColorTarget::Dpi(i) => 10 + i as u8,
        }
    }
}

struct I18n {
    applied: &'static str,
    battery: &'static str,
    no_mouse_header: &'static str,
    wireless: &'static str,
    wired: &'static str,
    tab_mouse: &'static str,
    tab_sensor: &'static str,
    tab_app: &'static str,
    add_stage: &'static str,
    polling_rate: &'static str,
    refresh_title: &'static str,
    debounce: &'static str,
    motion_sync: &'static str,
    ripple_control: &'static str,
    angle_snapping: &'static str,
    sleep_timeout: &'static str,
    pointer_precision: &'static str,
    pointer_speed: &'static str,
    tip_lod: &'static str,
    tip_debounce: &'static str,
    tip_motion_sync: &'static str,
    tip_ripple: &'static str,
    tip_angle: &'static str,
    tip_sleep: &'static str,
    lang: &'static str,
    bg_color: &'static str,
    transparent: &'static str,
    font_bold: &'static str,
    poll_rate: &'static str,
    auto_start: &'static str,
    sec: &'static str,
}

fn i18n(lang: Language) -> I18n {
    match lang {
        Language::Ko => I18n {
            applied: "적용됨",
            battery: "배터리 잔량",
            no_mouse_header: "마우스 연결 없음",
            wireless: "무선",
            wired: "유선",
            tab_mouse: "마우스",
            tab_sensor: "세부 설정",
            tab_app: "프로그램",
            add_stage: "+ 단계 추가",
            polling_rate: "폴링레이트 (Polling Rate)",
            refresh_title: "배터리 새로고침 및 재스캔",
            debounce: "디바운스 타임",
            motion_sync: "모션 싱크",
            ripple_control: "립플 컨트롤",
            angle_snapping: "앵글 스내핑",
            sleep_timeout: "절전 대기 시간",
            pointer_precision: "포인터 정밀도 향상",
            pointer_speed: "포인터 속도",
            tip_lod: "마우스를 패드에서 들었을 때 센서 인식이 끊기는 높이(Lift-off Distance)입니다. 낮을수록 커서 튐이 적습니다.",
            tip_debounce: "클릭 신호가 중복(더블 클릭)으로 인식되지 않도록 지연하는 시간입니다. 낮을수록 반응이 빠르지만 채터링이 생길 수 있습니다.",
            tip_motion_sync: "센서 데이터 전송 타이밍을 PC 폴링 주기에 맞춰 움직임을 부드럽게 보정합니다.",
            tip_ripple: "높은 DPI에서 발생할 수 있는 미세한 커서 떨림을 줄여줍니다.",
            tip_angle: "마우스 이동 궤적을 직선에 가깝게 보정합니다. FPS 게임에서는 끄는 것을 권장합니다.",
            tip_sleep: "일정 시간 움직임이나 클릭이 없으면 배터리를 아끼기 위해 절전 모드로 전환합니다.",
            lang: "언어",
            bg_color: "배경 색상",
            transparent: "투명",
            font_bold: "폰트 굵게",
            poll_rate: "배터리 확인 주기",
            auto_start: "프로그램 자동 시작",
            sec: "초",
        },
        Language::En => I18n {
            applied: "Applied",
            battery: "Battery",
            no_mouse_header: "No Mouse Detected",
            wireless: "Wireless",
            wired: "Wired",
            tab_mouse: "Mouse",
            tab_sensor: "Advanced",
            tab_app: "App",
            add_stage: "+ Add Stage",
            polling_rate: "Polling Rate",
            refresh_title: "Refresh battery & rescan",
            debounce: "Debounce Time",
            motion_sync: "Motion Sync",
            ripple_control: "Ripple Control",
            angle_snapping: "Angle Snapping",
            sleep_timeout: "Sleep Timeout",
            pointer_precision: "Enhance Pointer Precision",
            pointer_speed: "Pointer Speed",
            tip_lod: "Lift-off Distance: height at which the sensor stops tracking when lifted. Lower reduces cursor drift.",
            tip_debounce: "Delay to prevent accidental double-clicks. Lower feels faster but may cause chatter.",
            tip_motion_sync: "Syncs sensor reports with PC polling intervals for smoother tracking.",
            tip_ripple: "Reduces jitter and smoothing artifacts at high DPI settings.",
            tip_angle: "Snaps diagonal movements toward straight lines. Best turned off for FPS games.",
            tip_sleep: "Enters sleep mode after inactivity to conserve battery.",
            lang: "Language",
            bg_color: "Background",
            transparent: "Transparent",
            font_bold: "Bold Font",
            poll_rate: "Poll Interval",
            auto_start: "Start with Windows",
            sec: "s",
        },
        Language::ZhCn => I18n {
            applied: "已应用",
            battery: "电池电量",
            no_mouse_header: "未检测到鼠标",
            wireless: "无线",
            wired: "有线",
            tab_mouse: "鼠标",
            tab_sensor: "高级设置",
            tab_app: "程序",
            add_stage: "+ 添加档位",
            polling_rate: "回报率 (Polling Rate)",
            refresh_title: "刷新电量并重新扫描",
            debounce: "按键防抖时间",
            motion_sync: "移动同步",
            ripple_control: "波纹修正",
            angle_snapping: "直线修正",
            sleep_timeout: "休眠等待时间",
            pointer_precision: "提高指针精确度",
            pointer_speed: "指针速度",
            tip_lod: "静默高度 (LOD)：抬起鼠标时传感器停止识别的高度。越低越不易飘移。",
            tip_debounce: "防止误双击的延迟时间。越低响应越快，但可能出现连击。",
            tip_motion_sync: "将传感器上报与电脑回报周期同步，使移动更顺滑。",
            tip_ripple: "减少高 DPI 下可能出现的轻微抖动。",
            tip_angle: "将斜线移动修正为接近直线。FPS 游戏建议关闭。",
            tip_sleep: "无操作一段时间后进入休眠以节省电量。",
            lang: "语言",
            bg_color: "背景颜色",
            transparent: "透明",
            font_bold: "字体加粗",
            poll_rate: "电量检测间隔",
            auto_start: "开机自启动",
            sec: "秒",
        },
        Language::ZhTw => I18n {
            applied: "已套用",
            battery: "電池電量",
            no_mouse_header: "未偵測到滑鼠",
            wireless: "無線",
            wired: "有線",
            tab_mouse: "滑鼠",
            tab_sensor: "進階設定",
            tab_app: "程式",
            add_stage: "+ 新增階段",
            polling_rate: "回報率 (Polling Rate)",
            refresh_title: "重新整理電量與掃描",
            debounce: "按鍵防抖時間",
            motion_sync: "移動同步",
            ripple_control: "波紋修正",
            angle_snapping: "直線修正",
            sleep_timeout: "休眠等待時間",
            pointer_precision: "增強指標精確度",
            pointer_speed: "指標速度",
            tip_lod: "靜默高度 (LOD)：抬起滑鼠時感應器停止追蹤的高度。",
            tip_debounce: "防止誤雙擊的延遲時間。越低反應越快，但可能產生連點。",
            tip_motion_sync: "將感應器回報與電腦回報週期同步，使移動更平滑。",
            tip_ripple: "降低高 DPI 下可能出現的細微抖動。",
            tip_angle: "將移動軌跡修正為接近直線。FPS 遊戲建議關閉。",
            tip_sleep: "閒置一段時間後進入休眠以節省電力。",
            lang: "語言",
            bg_color: "背景顏色",
            transparent: "透明",
            font_bold: "字體加粗",
            poll_rate: "電量檢查間隔",
            auto_start: "開機自動啟動",
            sec: "秒",
        },
        Language::Ja => I18n {
            applied: "適用済み",
            battery: "バッテリー残量",
            no_mouse_header: "マウス未検出",
            wireless: "ワイヤレス",
            wired: "有線",
            tab_mouse: "マウス",
            tab_sensor: "詳細設定",
            tab_app: "アプリ",
            add_stage: "+ 段階追加",
            polling_rate: "ポーリングレート",
            refresh_title: "残量更新・再スキャン",
            debounce: "デバウンス時間",
            motion_sync: "モーションシンク",
            ripple_control: "リップル制御",
            angle_snapping: "アングルスナップ",
            sleep_timeout: "スリープ時間",
            pointer_precision: "ポインターの精度を高める",
            pointer_speed: "ポインター速度",
            tip_lod: "リフトオフディスタンス(LOD)：マウスを持ち上げた際にセンサーが反応しなくなる高さ。",
            tip_debounce: "チャタリング（誤ダブルクリック）を防ぐ遅延時間。低いほど反応が速くなります。",
            tip_motion_sync: "センサー出力をPCのポーリング周期に同期させ、滑らかにします。",
            tip_ripple: "高DPI時に発生する細かなカーソルのブレを抑えます。",
            tip_angle: "斜めの動きを直線に近づけます。FPSゲームではOFF推奨。",
            tip_sleep: "一定時間操作がないと省電力のためスリープに入ります。",
            lang: "言語",
            bg_color: "背景色",
            transparent: "透過",
            font_bold: "太字フォント",
            poll_rate: "確認間隔",
            auto_start: "Windows起動時に開始",
            sec: "秒",
        },
        Language::Ru => I18n {
            applied: "Применено",
            battery: "Заряд батареи",
            no_mouse_header: "Мышь не найдена",
            wireless: "Беспровод.",
            wired: "Провод.",
            tab_mouse: "Мышь",
            tab_sensor: "Доп.",
            tab_app: "Программа",
            add_stage: "+ Добавить",
            polling_rate: "Частота опроса",
            refresh_title: "Обновить и пересканировать",
            debounce: "Задержка клика",
            motion_sync: "Motion Sync",
            ripple_control: "Подавление дрожи",
            angle_snapping: "Угловая привязка",
            sleep_timeout: "Таймер сна",
            pointer_precision: "Повышенная точность указателя",
            pointer_speed: "Скорость указателя",
            tip_lod: "Высота отрыва (LOD): высота, на которой сенсор перестаёт отслеживать поверхность.",
            tip_debounce: "Задержка против двойных кликов. Ниже — быстрее отклик, но возможен дребезг.",
            tip_motion_sync: "Синхронизирует данные сенсора с частотой опроса ПК.",
            tip_ripple: "Уменьшает мелкое дрожание курсора при высоком DPI.",
            tip_angle: "Сглаживает движение к прямой линии. Для FPS рекомендуется выключить.",
            tip_sleep: "Переход в сон при бездействии для экономии заряда.",
            lang: "Язык",
            bg_color: "Фон",
            transparent: "Прозрачный",
            font_bold: "Жирный шрифт",
            poll_rate: "Интервал опроса",
            auto_start: "Автозапуск с Windows",
            sec: "с",
        },
        Language::Es => I18n {
            applied: "Aplicado",
            battery: "Batería",
            no_mouse_header: "Ratón no detectado",
            wireless: "Inalámbrico",
            wired: "Con cable",
            tab_mouse: "Ratón",
            tab_sensor: "Avanzado",
            tab_app: "App",
            add_stage: "+ Añadir",
            polling_rate: "Tasa de sondeo",
            refresh_title: "Actualizar batería y reescanear",
            debounce: "Tiempo debounce",
            motion_sync: "Motion Sync",
            ripple_control: "Control de ripple",
            angle_snapping: "Ajuste angular",
            sleep_timeout: "Tiempo de reposo",
            pointer_precision: "Mejorar precisión del puntero",
            pointer_speed: "Velocidad del puntero",
            tip_lod: "Distancia de levantamiento (LOD): altura a la que el sensor deja de rastrear.",
            tip_debounce: "Retardo para evitar dobles clics accidentales.",
            tip_motion_sync: "Sincroniza el sensor con el intervalo de sondeo del PC.",
            tip_ripple: "Reduce la vibración del cursor en DPI altos.",
            tip_angle: "Ajusta los movimientos diagonales hacia líneas rectas. Desactivar para FPS.",
            tip_sleep: "Activa el modo reposo por inactividad para ahorrar batería.",
            lang: "Idioma",
            bg_color: "Fondo",
            transparent: "Transparente",
            font_bold: "Fuente en negrita",
            poll_rate: "Intervalo",
            auto_start: "Iniciar con Windows",
            sec: "s",
        },
        Language::Pt => I18n {
            applied: "Aplicado",
            battery: "Bateria",
            no_mouse_header: "Mouse não detectado",
            wireless: "Sem fio",
            wired: "Com fio",
            tab_mouse: "Mouse",
            tab_sensor: "Avançado",
            tab_app: "App",
            add_stage: "+ Adicionar",
            polling_rate: "Taxa de polling",
            refresh_title: "Atualizar bateria e reescanear",
            debounce: "Tempo debounce",
            motion_sync: "Motion Sync",
            ripple_control: "Controle de ripple",
            angle_snapping: "Angle Snapping",
            sleep_timeout: "Tempo de suspensão",
            pointer_precision: "Aprimorar precisão do ponteiro",
            pointer_speed: "Velocidade do ponteiro",
            tip_lod: "Distância de levantamento (LOD): altura em que o sensor para de rastrear.",
            tip_debounce: "Atraso para evitar cliques duplos acidentais.",
            tip_motion_sync: "Sincroniza o sensor com o intervalo de polling do PC.",
            tip_ripple: "Reduz trepidação do cursor em DPI alto.",
            tip_angle: "Ajusta movimentos diagonais para linhas retas. Recomendado desligar em FPS.",
            tip_sleep: "Entra em suspensão por inatividade para economizar bateria.",
            lang: "Idioma",
            bg_color: "Fundo",
            transparent: "Transparente",
            font_bold: "Fonte em negrito",
            poll_rate: "Intervalo",
            auto_start: "Iniciar com o Windows",
            sec: "s",
        },
        Language::De => I18n {
            applied: "Übernommen",
            battery: "Akku",
            no_mouse_header: "Keine Maus erkannt",
            wireless: "Kabellos",
            wired: "Kabel",
            tab_mouse: "Maus",
            tab_sensor: "Erweitert",
            tab_app: "App",
            add_stage: "+ Stufe",
            polling_rate: "Abfragerate",
            refresh_title: "Akku aktualisieren & scannen",
            debounce: "Debounce-Zeit",
            motion_sync: "Motion Sync",
            ripple_control: "Ripple Control",
            angle_snapping: "Angle Snapping",
            sleep_timeout: "Ruhemodus",
            pointer_precision: "Zeigerbeschleunigung",
            pointer_speed: "Zeigergeschwindigkeit",
            tip_lod: "Lift-off-Distanz (LOD): Höhe, bei der der Sensor das Tracking beendet.",
            tip_debounce: "Verzögerung gegen versehentliche Doppelklicks.",
            tip_motion_sync: "Synchronisiert Sensorberichte mit der Abfragerate des PCs.",
            tip_ripple: "Reduziert Jitter bei hohen DPI-Werten.",
            tip_angle: "Glättet Bewegungen zu geraden Linien. Für FPS aus empfohlen.",
            tip_sleep: "Schaltet bei Inaktivität in den Ruhemodus, um Akku zu sparen.",
            lang: "Sprache",
            bg_color: "Hintergrund",
            transparent: "Transparent",
            font_bold: "Fettschrift",
            poll_rate: "Prüfintervall",
            auto_start: "Mit Windows starten",
            sec: "s",
        },
        Language::Fr => I18n {
            applied: "Appliqué",
            battery: "Batterie",
            no_mouse_header: "Souris non détectée",
            wireless: "Sans fil",
            wired: "Filaire",
            tab_mouse: "Souris",
            tab_sensor: "Avancé",
            tab_app: "App",
            add_stage: "+ Ajouter",
            polling_rate: "Taux de sondage",
            refresh_title: "Actualiser et rescanner",
            debounce: "Temps anti-rebond",
            motion_sync: "Motion Sync",
            ripple_control: "Contrôle ripple",
            angle_snapping: "Magnétisme d'angle",
            sleep_timeout: "Veille",
            pointer_precision: "Précision du pointeur",
            pointer_speed: "Vitesse du pointeur",
            tip_lod: "Distance de décrochage (LOD) : hauteur à laquelle le capteur cesse de suivre.",
            tip_debounce: "Délai pour éviter les doubles clics accidentels.",
            tip_motion_sync: "Synchronise le capteur avec le taux de sondage du PC.",
            tip_ripple: "Réduit la gigue du curseur à haut DPI.",
            tip_angle: "Aligne les mouvements diagonaux. Recommandé désactivé pour les FPS.",
            tip_sleep: "Passe en veille après inactivité pour économiser la batterie.",
            lang: "Langue",
            bg_color: "Arrière-plan",
            transparent: "Transparent",
            font_bold: "Police grasse",
            poll_rate: "Intervalle",
            auto_start: "Lancer avec Windows",
            sec: "s",
        },
    }
}

fn sleep_label(lang: Language, secs: u16) -> &'static str {
    match (lang, secs) {
        (Language::Ko, 30) => "30초",
        (Language::Ko, 60) => "1분",
        (Language::Ko, 120) => "2분",
        (Language::Ko, 300) => "5분",
        (Language::Ko, 600) => "10분",
        (Language::Ko, _) => "사용 안 함",
        (Language::ZhCn, 30) => "30秒",
        (Language::ZhCn, 60) => "1分钟",
        (Language::ZhCn, 120) => "2分钟",
        (Language::ZhCn, 300) => "5分钟",
        (Language::ZhCn, 600) => "10分钟",
        (Language::ZhCn, _) => "永不",
        (Language::ZhTw, 30) => "30秒",
        (Language::ZhTw, 60) => "1分鐘",
        (Language::ZhTw, 120) => "2分鐘",
        (Language::ZhTw, 300) => "5分鐘",
        (Language::ZhTw, 600) => "10分鐘",
        (Language::ZhTw, _) => "永不",
        (Language::Ja, 30) => "30秒",
        (Language::Ja, 60) => "1分",
        (Language::Ja, 120) => "2分",
        (Language::Ja, 300) => "5分",
        (Language::Ja, 600) => "10分",
        (Language::Ja, _) => "なし",
        (Language::Ru, 30) => "30 с",
        (Language::Ru, 60) => "1 мин",
        (Language::Ru, 120) => "2 мин",
        (Language::Ru, 300) => "5 мин",
        (Language::Ru, 600) => "10 мин",
        (Language::Ru, _) => "Выкл",
        (Language::Es | Language::Pt, 30) => "30 s",
        (Language::Es | Language::Pt, 60) => "1 min",
        (Language::Es | Language::Pt, 120) => "2 min",
        (Language::Es | Language::Pt, 300) => "5 min",
        (Language::Es | Language::Pt, 600) => "10 min",
        (Language::Es, _) => "Nunca",
        (Language::Pt, _) => "Nunca",
        (Language::De, 30) => "30 s",
        (Language::De, 60) => "1 Min",
        (Language::De, 120) => "2 Min",
        (Language::De, 300) => "5 Min",
        (Language::De, 600) => "10 Min",
        (Language::De, _) => "Nie",
        (Language::Fr, 30) => "30 s",
        (Language::Fr, 60) => "1 min",
        (Language::Fr, 120) => "2 min",
        (Language::Fr, 300) => "5 min",
        (Language::Fr, 600) => "10 min",
        (Language::Fr, _) => "Jamais",
        (_, 30) => "30s",
        (_, 60) => "1m",
        (_, 120) => "2m",
        (_, 300) => "5m",
        (_, 600) => "10m",
        (_, _) => "Never",
    }
}

fn format_battery_eta(lang: Language, pct: u8, hz: u16) -> String {
    let base_hours: f32 = match hz {
        125 => 100.0,
        250 => 95.0,
        500 => 88.0,
        1000 => 80.0,
        2000 => 48.0,
        4000 => 28.0,
        8000 => 16.0,
        _ => 80.0,
    };
    let hours = (base_hours * pct as f32) / 100.0;
    let h = hours.round() as u32;
    let m = ((hours * 60.0).round() as u32).max(10);
    match lang {
        Language::Ko => {
            if hours >= 1.0 {
                format!("약 {h}시간")
            } else {
                format!("약 {m}분")
            }
        }
        Language::ZhCn | Language::ZhTw => {
            if hours >= 1.0 {
                format!("约 {h} 小时")
            } else {
                format!("约 {m} 分钟")
            }
        }
        Language::Ja => {
            if hours >= 1.0 {
                format!("約 {h}時間")
            } else {
                format!("約 {m}分")
            }
        }
        Language::Ru => {
            if hours >= 1.0 {
                format!("~{h} ч")
            } else {
                format!("~{m} мин")
            }
        }
        _ => {
            if hours >= 1.0 {
                format!("~{h}h")
            } else {
                format!("~{m}m")
            }
        }
    }
}

pub fn load_fonts_for_language(ctx: &egui::Context, lang: Language) {
    let mut fonts = FontDefinitions::default();
    let is_non_ko_cjk = matches!(lang, Language::ZhCn | Language::ZhTw | Language::Ja);
    let candidates: &[&str] = match lang {
        Language::ZhCn => &[r"C:\Windows\Fonts\msyh.ttc"],
        Language::ZhTw => &[r"C:\Windows\Fonts\msjh.ttc"],
        Language::Ja => &[
            r"C:\Windows\Fonts\YuGothR.ttc",
            r"C:\Windows\Fonts\msgothic.ttc",
        ],
        _ => &[
            r"C:\Windows\Fonts\malgun.ttf",
            r"C:\Windows\Fonts\malgunbd.ttf",
            r"C:\Windows\Fonts\gulim.ttc",
        ],
    };
    let mut inserted_primary = false;
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("primary_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "primary_ui".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("primary_ui".to_owned());
            inserted_primary = true;
            break;
        }
    }
    // Always keep Korean fallback loaded when Chinese/Japanese is active
    // so "한국어" in the language selector never renders as tofu boxes.
    if is_non_ko_cjk || !inserted_primary {
        for path in [
            r"C:\Windows\Fonts\malgun.ttf",
            r"C:\Windows\Fonts\malgunbd.ttf",
            r"C:\Windows\Fonts\gulim.ttc",
        ] {
            if let Ok(bytes) = std::fs::read(path) {
                let key = if inserted_primary {
                    "ko_fallback"
                } else {
                    "primary_ui"
                };
                fonts
                    .font_data
                    .insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                let prop = fonts.families.entry(FontFamily::Proportional).or_default();
                if inserted_primary {
                    prop.insert(1.min(prop.len()), key.to_owned());
                } else {
                    prop.insert(0, key.to_owned());
                }
                fonts
                    .families
                    .entry(FontFamily::Monospace)
                    .or_default()
                    .push(key.to_owned());
                break;
            }
        }
    }
    ctx.set_fonts(fonts);
}

pub fn setup_fonts_and_style(ctx: &egui::Context, lang: Language) {
    load_fonts_for_language(ctx, lang);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BG_PANEL;
    style.visuals.window_fill = BG_PANEL;
    style.visuals.window_stroke = Stroke::new(1.0_f32, BORDER_PANEL);
    style.visuals.window_corner_radius = CornerRadius::same(0);
    style.visuals.extreme_bg_color = BG_TRACK;
    style.visuals.faint_bg_color = BG_BATTERY;
    style.visuals.override_text_color = Some(TEXT_PRIMARY);
    style.visuals.selection.bg_fill = ACCENT_FILL;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_BORDER);
    style.visuals.slider_trailing_fill = true;

    style.visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, SEPARATOR_COLOR);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    style.visuals.widgets.noninteractive.corner_radius = CornerRadius::same(3);

    style.visuals.widgets.inactive.bg_fill = BG_WIDGET;
    style.visuals.widgets.inactive.weak_bg_fill = BG_WIDGET;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_WIDGET);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    style.visuals.widgets.hovered.bg_fill = BG_WIDGET_HOVER;
    style.visuals.widgets.hovered.weak_bg_fill = BG_WIDGET_HOVER;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x5A, 0x5A, 0x5A));
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

    style.visuals.widgets.active.bg_fill = ACCENT_FILL;
    style.visuals.widgets.active.weak_bg_fill = ACCENT_FILL;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_BORDER);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(3);

    style.spacing.item_spacing = Vec2::new(6.0, 6.0);
    style.spacing.slider_width = 74.0;
    ctx.set_style(style);
}

#[cfg(windows)]
fn compute_popup_position(pixels_per_point: f32) -> Pos2 {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};

    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work as *mut RECT as *mut std::ffi::c_void,
            0,
        );
    }
    let scale = pixels_per_point.max(0.5);
    let right_pt = work.right as f32 / scale;
    let bottom_pt = work.bottom as f32 / scale;
    let x = (right_pt - POPUP_WIDTH - 12.0).max(8.0);
    let y = (bottom_pt - POPUP_HEIGHT - 12.0).max(8.0);
    Pos2::new(x, y)
}

#[cfg(not(windows))]
fn compute_popup_position(_pixels_per_point: f32) -> Pos2 {
    Pos2::new(100.0, 100.0)
}

#[cfg(windows)]
pub fn find_popup_hwnd() -> isize {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

    let title: Vec<u16> = OsStr::new("ATK Helper").encode_wide().chain(Some(0)).collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    hwnd as isize
}

#[cfg(not(windows))]
pub fn find_popup_hwnd() -> isize {
    0
}

#[cfg(windows)]
pub fn show_popup_window(hwnd: isize) {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, HWND_TOPMOST, SPI_GETWORKAREA, SW_SHOW, SWP_NOSIZE, SWP_SHOWWINDOW,
        SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
    };

    if hwnd == 0 {
        return;
    }
    let hwnd = hwnd as HWND;
    unsafe {
        let mut work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work as *mut RECT as *mut std::ffi::c_void,
            0,
        );
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) != 0 {
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            let x = (work.right - w - 12).max(work.left + 8);
            let y = (work.bottom - h - 12).max(work.top + 8);
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_SHOWWINDOW);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

#[cfg(not(windows))]
pub fn show_popup_window(_hwnd: isize) {}

#[cfg(windows)]
fn get_enhance_pointer_precision() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETMOUSE, SystemParametersInfoW};
    let mut params: [i32; 3] = [0; 3];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETMOUSE,
            0,
            params.as_mut_ptr() as *mut std::ffi::c_void,
            0,
        )
    };
    ok != 0 && params[2] != 0
}

#[cfg(not(windows))]
fn get_enhance_pointer_precision() -> bool {
    false
}

#[cfg(windows)]
fn set_enhance_pointer_precision(enable: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_SETMOUSE, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    };
    let mut params: [i32; 3] = if enable { [6, 10, 1] } else { [0, 0, 0] };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSE,
            0,
            params.as_mut_ptr() as *mut std::ffi::c_void,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    ok != 0
}

#[cfg(not(windows))]
fn set_enhance_pointer_precision(_enable: bool) -> bool {
    true
}

#[cfg(windows)]
fn get_pointer_speed() -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETMOUSESPEED, SystemParametersInfoW};
    let mut speed: i32 = 10;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETMOUSESPEED,
            0,
            &mut speed as *mut i32 as *mut std::ffi::c_void,
            0,
        )
    };
    if ok != 0 { speed.clamp(1, 20) } else { 10 }
}

#[cfg(not(windows))]
fn get_pointer_speed() -> i32 {
    10
}

#[cfg(windows)]
fn set_pointer_speed(speed: i32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_SETMOUSESPEED, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    };
    let clamped = speed.clamp(1, 20) as usize;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSESPEED,
            0,
            clamped as *mut std::ffi::c_void,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    ok != 0
}

#[cfg(not(windows))]
fn set_pointer_speed(_speed: i32) -> bool {
    true
}

pub struct AtkHelperApp {
    shared: Arc<Mutex<SharedState>>,
    worker_tx: mpsc::Sender<WorkerCmd>,
    ui_rx: mpsc::Receiver<TrayEvent>,
    tray: TrayHandle,
    popup_hwnd: Arc<AtomicIsize>,
    popup_visible: Arc<AtomicBool>,
    popup_hidden_at: Arc<Mutex<Option<Instant>>>,
    active_tab: ActiveTab,
    visible: bool,
    startup_frames: u8,
    shown_at: Option<Instant>,
    exiting: bool,
    applied_at: Option<Instant>,
    synced_from_hw: bool,
    pointer_precision: bool,
    pointer_speed: i32,
    pointer_speed_text: String,
    // Editable text buffers for numeric & hex inputs (no native spinners)
    dpi_text_bufs: Vec<String>,
    debounce_text: String,
    poll_text: String,
    open_color_picker: Option<ColorTarget>,
}

impl AtkHelperApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Arc<Mutex<SharedState>>,
        worker_tx: mpsc::Sender<WorkerCmd>,
        ui_rx: mpsc::Receiver<TrayEvent>,
        tray: TrayHandle,
        egui_ctx_slot: Arc<Mutex<Option<egui::Context>>>,
        popup_hwnd: Arc<AtomicIsize>,
        popup_visible: Arc<AtomicBool>,
        popup_hidden_at: Arc<Mutex<Option<Instant>>>,
    ) -> Self {
        let initial_lang = { shared.lock().unwrap().config.language };
        setup_fonts_and_style(&cc.egui_ctx, initial_lang);
        if let Ok(mut slot) = egui_ctx_slot.lock() {
            *slot = Some(cc.egui_ctx.clone());
        }
        let hwnd = find_popup_hwnd();
        if hwnd != 0 {
            popup_hwnd.store(hwnd, Ordering::SeqCst);
        }

        let (dpi_bufs, debounce_str, poll_str) = {
            let guard = shared.lock().unwrap();
            (
                guard
                    .mouse
                    .settings
                    .dpi_stages
                    .iter()
                    .map(|v| v.to_string())
                    .collect(),
                guard.mouse.settings.debounce_ms.to_string(),
                guard.config.poll_rate_secs.to_string(),
            )
        };

        let initial_pointer_speed = get_pointer_speed();

        Self {
            shared,
            worker_tx,
            ui_rx,
            tray,
            popup_hwnd,
            popup_visible,
            popup_hidden_at,
            active_tab: ActiveTab::Mouse,
            visible: false,
            startup_frames: 0,
            shown_at: None,
            exiting: false,
            applied_at: None,
            synced_from_hw: false,
            pointer_precision: get_enhance_pointer_precision(),
            pointer_speed: initial_pointer_speed,
            pointer_speed_text: initial_pointer_speed.to_string(),
            dpi_text_bufs: dpi_bufs,
            debounce_text: debounce_str,
            poll_text: poll_str,
            open_color_picker: None,
        }
    }

    fn flash_applied(&mut self) {
        self.applied_at = Some(Instant::now());
    }

    fn set_visible(&mut self, ctx: &egui::Context, show: bool) {
        self.visible = show;
        self.popup_visible.store(show, Ordering::SeqCst);
        self.startup_frames = 2;
        if self.popup_hwnd.load(Ordering::SeqCst) == 0 {
            let hwnd = find_popup_hwnd();
            if hwnd != 0 {
                self.popup_hwnd.store(hwnd, Ordering::SeqCst);
            }
        }
        if show {
            self.pointer_precision = get_enhance_pointer_precision();
            self.pointer_speed = get_pointer_speed();
            self.pointer_speed_text = self.pointer_speed.to_string();
            let pos = compute_popup_position(ctx.pixels_per_point());
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            self.shown_at = Some(Instant::now());
        } else {
            self.open_color_picker = None;
            if let Ok(mut g) = self.popup_hidden_at.lock() {
                *g = Some(Instant::now());
            }
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.shown_at = None;
        }
        ctx.request_repaint();
    }

    fn rebuild_and_push_icon(&self, state: &mut SharedState) {
        let text = if state.mouse.connected {
            state
                .mouse
                .battery_pct
                .map(|b| b.to_string())
                .unwrap_or_else(|| "-".to_string())
        } else {
            "-".to_string()
        };
        let fg = battery_color_rgb(state.mouse.wired, state.mouse.battery_pct);
        let rendered = render_icon_rgba(&text, fg, None, state.config.icon_bold);
        let tooltip = if let Some(name) = state.mouse.model_name {
            match state.mouse.battery_pct {
                Some(pct) => format!("{name} ({pct}%)"),
                None => name.to_string(),
            }
        } else {
            "No Mouse Detected".to_string()
        };
        state.icon = rendered.clone();
        state.icon_version = state.icon_version.wrapping_add(1);
        self.tray.update_icon(rendered, tooltip);
    }

    fn process_tray_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.ui_rx.try_recv() {
            match ev {
                TrayEvent::LeftClick => {
                    let next = !self.visible;
                    self.set_visible(ctx, next);
                }
                TrayEvent::Refresh | TrayEvent::DeviceChanged => {
                    let _ = self.worker_tx.send(WorkerCmd::RefreshNow);
                }
                TrayEvent::Exit => {
                    self.exiting = true;
                    let _ = self.worker_tx.send(WorkerCmd::Shutdown);
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for AtkHelperApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_tray_events(ctx);

        // Hide instead of closing when user triggers window close
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.set_visible(ctx, false);
            return;
        }

        // Hide on focus-out (with short grace period right after opening from tray)
        if self.visible {
            let focused = ctx.input(|i| i.focused);
            let grace_elapsed = self
                .shown_at
                .map(|t| t.elapsed() > Duration::from_millis(400))
                .unwrap_or(true);
            if !focused && grace_elapsed {
                self.set_visible(ctx, false);
                return;
            }
        }

        if !self.visible {
            // eframe 0.31 unconditionally calls window.set_visible(true) after the
            // first rendered frame, ignoring ViewportBuilder::with_visible(false).
            // Re-hide on the second frame so the hidden window never stays visible.
            if self.startup_frames == 0 {
                self.startup_frames = 1;
                ctx.request_repaint();
            } else if self.startup_frames == 1 {
                self.startup_frames = 2;
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
            return;
        }

        let (lang, connected, mouse_snapshot) = {
            let guard = self.shared.lock().unwrap();
            if guard.mouse.settings_synced && !self.synced_from_hw {
                self.dpi_text_bufs = guard
                    .mouse
                    .settings
                    .dpi_stages
                    .iter()
                    .map(|v| v.to_string())
                    .collect();
                self.debounce_text = guard.mouse.settings.debounce_ms.to_string();
                self.synced_from_hw = true;
            } else if !guard.mouse.settings_synced {
                self.synced_from_hw = false;
            }
            (
                guard.config.language,
                guard.mouse.connected,
                guard.mouse.clone(),
            )
        };

        let t = i18n(lang);
        let active_rgb = battery_color_rgb(mouse_snapshot.wired, mouse_snapshot.battery_pct);
        let active_color = Color32::from_rgb(active_rgb[0], active_rgb[1], active_rgb[2]);

        // Applied badge opacity (no fade-in, 0.7s hold, 0.3s fade-out)
        let applied_alpha = if let Some(at) = self.applied_at {
            let elapsed = at.elapsed().as_secs_f32();
            if elapsed < 0.7 {
                ctx.request_repaint_after(Duration::from_millis(50));
                1.0
            } else if elapsed < 1.0 {
                ctx.request_repaint_after(Duration::from_millis(16));
                1.0 - (elapsed - 0.7) / 0.3
            } else {
                self.applied_at = None;
                0.0
            }
        } else {
            0.0
        };

        let panel_frame = Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(0))
            .inner_margin(Margin::symmetric(14, 12));

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;

                // ---------------- Header ----------------
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    // Left: device name + Applied badge + status line
                    let middle_width = ui.available_width().max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(middle_width, 38.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                let title = if connected {
                                    mouse_snapshot.model_name.unwrap_or("ATK Mouse")
                                } else {
                                    t.no_mouse_header
                                };
                                ui.label(
                                    RichText::new(title)
                                        .size(13.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                if applied_alpha > 0.01 {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let a = (applied_alpha * 255.0).round() as u8;
                                        let c = Color32::from_rgba_unmultiplied(
                                            APPLIED_GREEN.r(),
                                            APPLIED_GREEN.g(),
                                            APPLIED_GREEN.b(),
                                            a,
                                        );
                                        ui.label(RichText::new(t.applied).size(11.0).strong().color(c));
                                    });
                                }
                            });

                            let status_line = if connected {
                                let mode = if mouse_snapshot.wired {
                                    t.wired
                                } else {
                                    t.wireless
                                };
                                let dpi = mouse_snapshot.settings.active_dpi();
                                let hz = mouse_snapshot.settings.polling_rate_hz;
                                let hz_str = if hz >= 1000 {
                                    format!("{}KHz", hz / 1000)
                                } else {
                                    format!("{hz}Hz")
                                };
                                format!("{mode} · {dpi} DPI · {hz_str}")
                            } else {
                                String::new()
                            };
                            ui.label(RichText::new(status_line).size(11.0).color(TEXT_SECONDARY));
                        },
                    );
                });

                // ---------------- Battery Section ----------------
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 28.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(RichText::new(t.battery).size(12.0).color(TEXT_SECONDARY));
                        let (pct_text, pct_color) = if connected {
                            match mouse_snapshot.battery_pct {
                                Some(p) => (format!("{p}%"), active_color),
                                None => ("-".to_string(), TEXT_MUTED),
                            }
                        } else {
                            ("-".to_string(), TEXT_MUTED)
                        };
                        ui.label(RichText::new(pct_text).size(16.0).strong().color(pct_color));

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let resp = refresh_icon_button(ui, t.refresh_title);
                            if resp.clicked() {
                                self.synced_from_hw = false;
                                let _ = self.worker_tx.send(WorkerCmd::RefreshNow);
                            }
                            if connected && !mouse_snapshot.wired {
                                if let Some(pct) = mouse_snapshot.battery_pct {
                                    let eta = format_battery_eta(
                                        lang,
                                        pct,
                                        mouse_snapshot.settings.polling_rate_hz,
                                    );
                                    ui.label(RichText::new(eta).size(11.0).color(TEXT_MUTED));
                                }
                            }
                        });
                    },
                );
                ui.separator();

                // ---------------- Tabs ----------------
                Frame::new()
                    .fill(BG_TRACK)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(2))
                    .show(ui, |ui| {
                        let tabs: &[(ActiveTab, &str)] = &[
                            (ActiveTab::Mouse, t.tab_mouse),
                            (ActiveTab::Advanced, t.tab_sensor),
                            (ActiveTab::App, t.tab_app),
                        ];
                        let tab_count = tabs.len() as f32;
                        let tab_w = (ui.available_width() - 2.0 * (tab_count - 1.0)) / tab_count;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for &(tab, label) in tabs {
                                let selected = self.active_tab == tab;
                                if tab_button(ui, label, selected, tab_w).clicked() {
                                    self.active_tab = tab;
                                    self.open_color_picker = None;
                                }
                            }
                        });
                    });

                // ---------------- Footer (pinned to very bottom on all tabs) ----------------
                let remaining_h = ui.available_height();
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), remaining_h),
                    Layout::bottom_up(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(concat!("ATK Helper v", env!("CARGO_PKG_VERSION")))
                                    .size(10.5)
                                    .color(TEXT_MUTED),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if heart_icon_button(ui, "Buy Me a Coffee").clicked() {
                                    open_url("https://buymeacoffee.com/pgjsf");
                                }
                                if git_icon_button(ui, "GitHub").clicked() {
                                    open_url("https://github.com/PGJSF/ATK-Helper");
                                }
                            });
                        });
                        ui.separator();

                        // Tab Body takes all space above the separator
                        let body_h = ui.available_height().max(0.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), body_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 10.0;
                                match self.active_tab {
                                    ActiveTab::Mouse => self.render_mouse_tab(ui, &t, connected),
                                    ActiveTab::Advanced => {
                                        self.render_advanced_tab(ui, &t, lang, connected)
                                    }
                                    ActiveTab::App => self.render_app_tab(ui, &t),
                                }
                            },
                        );
                    },
                );
            });

        // Draw crisp 1px outer border inside the viewport on top of all content
        let border_rect = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(
            Order::Foreground,
            egui::Id::new("window_border"),
        ))
        .rect_stroke(
            border_rect,
            CornerRadius::same(0),
            Stroke::new(1.0_f32, BORDER_PANEL),
            StrokeKind::Inside,
        );
    }
}

impl AtkHelperApp {
    fn render_mouse_tab(&mut self, ui: &mut Ui, t: &I18n, connected: bool) {
        let mut send_cmd: Option<MouseSettingCommand> = None;

        ui.add_enabled_ui(connected, |ui| {
            let mut guard = self.shared.lock().unwrap();
            let max_hz = guard.mouse.max_polling_hz;
            let settings = &mut guard.mouse.settings;

            // Sync text buffers and colors with dpi_stages length
            if self.dpi_text_bufs.len() != settings.dpi_stages.len() {
                self.dpi_text_bufs = settings.dpi_stages.iter().map(|v| v.to_string()).collect();
            }
            while settings.dpi_colors.len() < settings.dpi_stages.len() {
                let next_color = DEFAULT_DPI_COLORS[settings.dpi_colors.len() % DEFAULT_DPI_COLORS.len()];
                settings.dpi_colors.push(next_color);
            }
            settings.dpi_colors.truncate(settings.dpi_stages.len());

            // Section 1: DPI
            ui.horizontal(|ui| {
                ui.label(RichText::new("DPI").size(11.0).strong().color(TEXT_MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let can_add = settings.dpi_stages.len() < 4;
                    let add_btn = egui::Button::new(
                        RichText::new(t.add_stage).size(11.0).color(TEXT_PRIMARY),
                    )
                    .fill(BG_WIDGET)
                    .stroke(Stroke::new(1.0_f32, BORDER_WIDGET))
                    .corner_radius(CornerRadius::same(3));
                    if ui
                        .add_enabled(can_add, add_btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        let last = settings.dpi_stages.last().copied().unwrap_or(800);
                        let next = if last < 3200 { last * 2 } else { last + 800 }.min(26000);
                        let rounded = ((next + 25) / 50 * 50).clamp(50, 26000);
                        let next_color = DEFAULT_DPI_COLORS[settings.dpi_stages.len() % DEFAULT_DPI_COLORS.len()];
                        settings.dpi_stages.push(rounded);
                        settings.dpi_colors.push(next_color);
                        settings.active_dpi_stage = settings.dpi_stages.len() - 1;
                        self.dpi_text_bufs.push(rounded.to_string());
                        send_cmd = Some(MouseSettingCommand::SetDpiStages {
                            stages: settings.dpi_stages.clone(),
                            active_stage: settings.active_dpi_stage,
                        });
                    }
                });
            });

            ui.add_space(4.0);

            let stage_count = settings.dpi_stages.len();
            let mut delete_idx: Option<usize> = None;
            let mut select_idx: Option<usize> = None;

            for idx in 0..stage_count {
                let is_active = settings.active_dpi_stage == idx;
                let row_fill = if is_active {
                    DPI_ACTIVE_BG
                } else {
                    Color32::TRANSPARENT
                };
                let row_stroke = if is_active {
                    Stroke::new(1.0_f32, ACCENT_BORDER)
                } else {
                    Stroke::NONE
                };

                let frame_resp = Frame::new()
                    .fill(row_fill)
                    .stroke(row_stroke)
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;

                            // Stage label (clickable to activate stage)
                            let tag_color = if is_active {
                                Color32::from_rgb(0xDB, 0xEA, 0xFE)
                            } else {
                                TEXT_SECONDARY
                            };
                            let tag_resp = ui
                                .add_sized(
                                    [36.0, 22.0],
                                    egui::Label::new(
                                        RichText::new(format!("DPI {}", idx + 1))
                                            .size(11.0)
                                            .strong()
                                            .color(tag_color),
                                    )
                                    .selectable(false)
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if tag_resp.clicked() {
                                select_idx = Some(idx);
                            }

                            // Square color swatch (click to open color palette)
                            let mut dpi_rgb = settings.dpi_colors[idx];
                            let dpi_title = format!("DPI {}", idx + 1);
                            if color_picker_swatch(
                                ui,
                                ColorTarget::Dpi(idx),
                                &dpi_title,
                                Vec2::splat(16.0),
                                &mut dpi_rgb,
                                &mut self.open_color_picker,
                            ) {
                                settings.dpi_colors[idx] = dpi_rgb;
                                send_cmd = Some(MouseSettingCommand::SetDpiColor {
                                    stage: idx,
                                    rgb: dpi_rgb,
                                });
                            }

                            // Slider (fills remaining row width; live updates during drag, sends on drag_stopped)
                            let mut dpi_val = settings.dpi_stages[idx];
                            // Reserve space for: stepper (86) + spacing (6) + delete btn (24) + spacing (6)
                            let dynamic_slider_w = (ui.available_width() - 122.0).max(88.0);
                            ui.spacing_mut().slider_width = dynamic_slider_w;
                            let slider_resp = ui.add(
                                egui::Slider::new(&mut dpi_val, 50..=26000)
                                    .step_by(50.0)
                                    .show_value(false)
                                    .trailing_fill(true),
                            );
                            if slider_resp.changed() {
                                settings.dpi_stages[idx] = dpi_val;
                                self.dpi_text_bufs[idx] = dpi_val.to_string();
                            }
                            if slider_resp.drag_stopped() {
                                send_cmd = Some(MouseSettingCommand::SetDpiStages {
                                    stages: settings.dpi_stages.clone(),
                                    active_stage: settings.active_dpi_stage,
                                });
                            }

                            // Custom - / input / + stepper
                            let mut step_val = settings.dpi_stages[idx] as i32;
                            if number_stepper(
                                ui,
                                &mut step_val,
                                &mut self.dpi_text_bufs[idx],
                                50,
                                26000,
                                50,
                                44.0,
                            ) {
                                let rounded = ((step_val + 25) / 50 * 50).clamp(50, 26000) as u16;
                                settings.dpi_stages[idx] = rounded;
                                self.dpi_text_bufs[idx] = rounded.to_string();
                                send_cmd = Some(MouseSettingCommand::SetDpiStages {
                                    stages: settings.dpi_stages.clone(),
                                    active_stage: settings.active_dpi_stage,
                                });
                            }

                            // Delete stage button
                            let del_enabled = stage_count > 1;
                            let del_fg = if del_enabled {
                                Color32::from_rgb(0xF8, 0x71, 0x71)
                            } else {
                                TEXT_MUTED
                            };
                            let del_fill = if del_enabled {
                                Color32::from_rgb(0x3A, 0x23, 0x26)
                            } else {
                                BG_WIDGET
                            };
                            let del_border = if del_enabled {
                                Color32::from_rgb(0x6B, 0x34, 0x39)
                            } else {
                                BORDER_WIDGET
                            };
                            let del_clicked = ui
                                .add_enabled_ui(del_enabled, |ui| {
                                    square_close_button(
                                        ui,
                                        22.0,
                                        del_fg,
                                        del_fill,
                                        del_border,
                                        Color32::from_rgb(0x4C, 0x2A, 0x2E),
                                    )
                                })
                                .inner
                                .clicked();
                            if del_clicked {
                                delete_idx = Some(idx);
                            }
                        });
                    });
                let _ = frame_resp;
            }

            if let Some(idx) = select_idx {
                if settings.active_dpi_stage != idx {
                    settings.active_dpi_stage = idx;
                    send_cmd = Some(MouseSettingCommand::SetDpiStages {
                        stages: settings.dpi_stages.clone(),
                        active_stage: settings.active_dpi_stage,
                    });
                }
            }

            if let Some(idx) = delete_idx {
                if settings.dpi_stages.len() > 1 {
                    settings.dpi_stages.remove(idx);
                    settings.dpi_colors.remove(idx);
                    self.dpi_text_bufs.remove(idx);
                    self.open_color_picker = None;
                    if settings.active_dpi_stage >= idx && settings.active_dpi_stage > 0 {
                        settings.active_dpi_stage -= 1;
                    }
                    send_cmd = Some(MouseSettingCommand::SetDpiStages {
                        stages: settings.dpi_stages.clone(),
                        active_stage: settings.active_dpi_stage,
                    });
                }
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            // Section 2: Polling Rate
            ui.label(
                RichText::new(t.polling_rate)
                    .size(11.0)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.add_space(4.0);

            let btn_w = (ui.available_width() - 5.0 * 6.0) / 7.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for &(hz, label) in POLLING_RATES {
                    let selected = settings.polling_rate_hz == hz;
                    let supported = hz <= max_hz;
                    ui.add_enabled_ui(supported, |ui| {
                        if seg_button(ui, label, selected, btn_w).clicked() && !selected {
                            settings.polling_rate_hz = hz;
                            send_cmd = Some(MouseSettingCommand::SetPollingRate(hz));
                        }
                    });
                }
            });
        });

        if let Some(cmd) = send_cmd {
            let _ = self.worker_tx.send(WorkerCmd::ApplyMouseSetting(cmd));
            self.flash_applied();
        }

        // Section 3: Windows Enhance Pointer Precision & Pointer Speed (always available)
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        setting_row(ui, t.pointer_precision, None, |ui| {
            if toggle_switch(ui, &mut self.pointer_precision).changed() {
                if set_enhance_pointer_precision(self.pointer_precision) {
                    self.flash_applied();
                } else {
                    self.pointer_precision = !self.pointer_precision;
                }
            }
        });
        ui.separator();
        setting_row(ui, t.pointer_speed, None, |ui| {
            let mut val = self.pointer_speed;
            if number_stepper(ui, &mut val, &mut self.pointer_speed_text, 1, 20, 1, 28.0) {
                if set_pointer_speed(val) {
                    self.pointer_speed = val;
                    self.pointer_speed_text = val.to_string();
                    self.flash_applied();
                } else {
                    self.pointer_speed_text = self.pointer_speed.to_string();
                }
            }
            let mut slider_val = self.pointer_speed;
            ui.spacing_mut().slider_width = 72.0;
            let resp = ui.add(
                egui::Slider::new(&mut slider_val, 1..=20)
                    .step_by(1.0)
                    .show_value(false),
            );
            if resp.changed() {
                self.pointer_speed = slider_val;
                self.pointer_speed_text = slider_val.to_string();
            }
            if resp.drag_stopped() {
                if set_pointer_speed(slider_val) {
                    self.flash_applied();
                }
            }
        });
    }

    fn render_advanced_tab(&mut self, ui: &mut Ui, t: &I18n, lang: Language, connected: bool) {
        let mut send_cmd: Option<MouseSettingCommand> = None;

        ui.add_enabled_ui(connected, |ui| {
            let mut guard = self.shared.lock().unwrap();
            let settings = &mut guard.mouse.settings;

            // Row 1: LOD
            setting_row(ui, "LOD", Some(t.tip_lod), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if seg_button(ui, "2 mm", settings.lod_mm == 2, 58.0).clicked()
                    && settings.lod_mm != 2
                {
                    settings.lod_mm = 2;
                    send_cmd = Some(MouseSettingCommand::SetLod(2));
                }
                if seg_button(ui, "1 mm", settings.lod_mm == 1, 58.0).clicked()
                    && settings.lod_mm != 1
                {
                    settings.lod_mm = 1;
                    send_cmd = Some(MouseSettingCommand::SetLod(1));
                }
            });
            ui.separator();

            // Row 2: Debounce Time
            setting_row(ui, t.debounce, Some(t.tip_debounce), |ui| {
                ui.label(RichText::new("ms").size(11.5).color(TEXT_MUTED));
                let mut val = settings.debounce_ms as i32;
                if number_stepper(ui, &mut val, &mut self.debounce_text, 0, 20, 1, 28.0) {
                    settings.debounce_ms = val as u8;
                    self.debounce_text = val.to_string();
                    send_cmd = Some(MouseSettingCommand::SetDebounce(val as u8));
                }
                let mut slider_val = settings.debounce_ms;
                ui.spacing_mut().slider_width = 72.0;
                let resp = ui.add(
                    egui::Slider::new(&mut slider_val, 0..=20)
                        .step_by(1.0)
                        .show_value(false),
                );
                if resp.changed() {
                    settings.debounce_ms = slider_val;
                    self.debounce_text = slider_val.to_string();
                }
                if resp.drag_stopped() {
                    send_cmd = Some(MouseSettingCommand::SetDebounce(slider_val));
                }
            });
            ui.separator();

            // Row 3: Motion Sync
            setting_row(ui, t.motion_sync, Some(t.tip_motion_sync), |ui| {
                if toggle_switch(ui, &mut settings.motion_sync).changed() {
                    send_cmd = Some(MouseSettingCommand::SetMotionSync(settings.motion_sync));
                }
            });
            ui.separator();

            // Row 4: Ripple Control
            setting_row(ui, t.ripple_control, Some(t.tip_ripple), |ui| {
                if toggle_switch(ui, &mut settings.ripple_control).changed() {
                    send_cmd = Some(MouseSettingCommand::SetRippleControl(
                        settings.ripple_control,
                    ));
                }
            });
            ui.separator();

            // Row 5: Angle Snapping
            setting_row(ui, t.angle_snapping, Some(t.tip_angle), |ui| {
                if toggle_switch(ui, &mut settings.angle_snapping).changed() {
                    send_cmd = Some(MouseSettingCommand::SetAngleSnapping(
                        settings.angle_snapping,
                    ));
                }
            });
            ui.separator();

            // Row 6: Sleep Timeout
            setting_row(ui, t.sleep_timeout, Some(t.tip_sleep), |ui| {
                let current_label = sleep_label(lang, settings.sleep_timeout_secs);
                egui::ComboBox::from_id_salt("sleep_timeout_combo")
                    .selected_text(current_label)
                    .width(104.0)
                    .show_ui(ui, |ui| {
                        for &secs in SLEEP_OPTIONS {
                            if ui
                                .selectable_value(
                                    &mut settings.sleep_timeout_secs,
                                    secs,
                                    sleep_label(lang, secs),
                                )
                                .changed()
                            {
                                send_cmd = Some(MouseSettingCommand::SetSleepTimeout(secs));
                            }
                        }
                    });
            });
        });

        if let Some(cmd) = send_cmd {
            let _ = self.worker_tx.send(WorkerCmd::ApplyMouseSetting(cmd));
            self.flash_applied();
        }
    }

    fn render_app_tab(&mut self, ui: &mut Ui, t: &I18n) {
        let mut config_changed = false;
        let mut icon_changed = false;
        let mut autostart_applied = false;

        {
            let mut guard = self.shared.lock().unwrap();

            // 1. Language
            let prev_lang = guard.config.language;
            let mut new_lang = prev_lang;
            setting_row(ui, t.lang, None, |ui| {
                egui::ComboBox::from_id_salt("lang_combo")
                    .selected_text(prev_lang.label(prev_lang))
                    .width(148.0)
                    .show_ui(ui, |ui| {
                        for &lang in Language::ALL {
                            if ui
                                .selectable_value(&mut new_lang, lang, lang.label(prev_lang))
                                .changed()
                            {
                                guard.config.language = new_lang;
                                config_changed = true;
                            }
                        }
                    });
            });
            if new_lang != prev_lang {
                load_fonts_for_language(ui.ctx(), new_lang);
            }
            ui.separator();

            // 2. Icon Font Bold
            setting_row(ui, t.font_bold, None, |ui| {
                if toggle_switch(ui, &mut guard.config.icon_bold).changed() {
                    config_changed = true;
                    icon_changed = true;
                }
            });
            ui.separator();

            // 6. Battery Poll Interval
            setting_row(ui, t.poll_rate, None, |ui| {
                ui.label(RichText::new(t.sec).size(11.5).color(TEXT_MUTED));
                let mut val = guard.config.poll_rate_secs as i32;
                if number_stepper(ui, &mut val, &mut self.poll_text, 1, 3600, 5, 34.0) {
                    guard.config.poll_rate_secs = val as u64;
                    self.poll_text = val.to_string();
                    config_changed = true;
                }
                let mut slider_val = (guard.config.poll_rate_secs as u32).clamp(5, 300);
                ui.spacing_mut().slider_width = 72.0;
                let resp = ui.add(
                    egui::Slider::new(&mut slider_val, 5..=300)
                        .step_by(5.0)
                        .show_value(false),
                );
                if resp.changed() {
                    guard.config.poll_rate_secs = slider_val as u64;
                    self.poll_text = slider_val.to_string();
                }
                if resp.drag_stopped() {
                    config_changed = true;
                }
            });
            ui.separator();

            // 7. Auto Start with Windows
            setting_row(ui, t.auto_start, None, |ui| {
                if toggle_switch(ui, &mut guard.autostart).changed() {
                    if set_autostart_enabled(guard.autostart).is_err() {
                        // Revert if registry write failed
                        guard.autostart = !guard.autostart;
                    } else {
                        autostart_applied = true;
                    }
                }
            });

            if icon_changed {
                self.rebuild_and_push_icon(&mut guard);
            }
            if config_changed {
                let _ = guard.config.save();
            }
        }

        if config_changed {
            let _ = self.worker_tx.send(WorkerCmd::ConfigChanged);
            self.flash_applied();
        } else if autostart_applied {
            self.flash_applied();
        }
    }
}

// ---------------------------------------------------------------------------
// Custom flat egui widgets matching mockup.html (.popup.egui-mode)
// ---------------------------------------------------------------------------

fn setting_row(
    ui: &mut Ui,
    label: &str,
    tooltip: Option<&str>,
    add_control: impl FnOnce(&mut Ui),
) {
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.5).color(TEXT_PRIMARY));
        if let Some(tip) = tooltip {
            help_tip_above(ui, tip);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            add_control(ui);
        });
    });
    ui.add_space(3.0);
}

/// `?` help badge whose tooltip always pops up ABOVE the badge.
fn help_tip_above(ui: &mut Ui, tip: &str) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
    let resp = resp.on_hover_cursor(CursorIcon::Help);
    let hovered = resp.hovered();
    let bg = if hovered {
        Color32::from_rgb(0x23, 0x3A, 0x4E)
    } else {
        BG_WIDGET
    };
    let border = if hovered {
        ACCENT_BORDER
    } else {
        Color32::from_rgb(0x55, 0x55, 0x55)
    };
    let fg = if hovered {
        Color32::from_rgb(0xDB, 0xEA, 0xFE)
    } else {
        TEXT_SECONDARY
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(3),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "?",
        FontId::proportional(9.5),
        fg,
    );

    if hovered {
        let tip_w = 224.0;
        let tip_x = (rect.left() - 8.0).max(8.0).min(POPUP_WIDTH - tip_w - 8.0);
        // Position above the `?` badge using pivot(Align2::LEFT_BOTTOM)
        egui::Area::new(ui.make_persistent_id(("tip_above", label_hash(tip))))
            .order(Order::Tooltip)
            .fixed_pos(Pos2::new(tip_x, rect.top() - 6.0))
            .pivot(egui::Align2::LEFT_BOTTOM)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(BG_TRACK)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x55, 0x55, 0x55)))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_max_width(tip_w);
                        ui.label(RichText::new(tip).size(11.0).color(TEXT_PRIMARY));
                    });
            });
    }
}

fn label_hash(s: &str) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

fn square_close_button(
    ui: &mut Ui,
    size: f32,
    fg: Color32,
    bg: Color32,
    border: Color32,
    hover_bg: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let fill = if resp.hovered() && ui.is_enabled() {
        hover_bg
    } else {
        bg
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(3),
        fill,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let c = rect.center();
    let d = 3.8_f32;
    let stroke = Stroke::new(1.5_f32, fg);
    painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], stroke);
    painter.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x + d, c.y - d)], stroke);
    resp
}

fn color_picker_button(
    ui: &mut Ui,
    target: ColorTarget,
    title: &str,
    rgb: &mut [u8; 3],
    open_picker: &mut Option<ColorTarget>,
) -> bool {
    color_picker_swatch(ui, target, title, Vec2::new(34.0, 22.0), rgb, open_picker)
}

fn color_picker_swatch(
    ui: &mut Ui,
    target: ColorTarget,
    title: &str,
    swatch_size: Vec2,
    rgb: &mut [u8; 3],
    open_picker: &mut Option<ColorTarget>,
) -> bool {
    let mut changed = false;
    let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    let (rect, resp) = ui.allocate_exact_size(swatch_size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let is_open = *open_picker == Some(target);
    let border = if is_open || resp.hovered() {
        ACCENT_BORDER
    } else {
        BORDER_WIDGET
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(3),
        color,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    if resp.clicked() {
        *open_picker = if is_open { None } else { Some(target) };
    }

    if *open_picker == Some(target) {
        let popup_id = ui.make_persistent_id(("color_palette", target.id_num()));
        let mut close_clicked = false;
        let area_x = ((POPUP_WIDTH - 288.0) * 0.5).max(8.0);
        let area_y = 110.0;
        egui::Area::new(popup_id)
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(area_x, area_y))
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_PANEL))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        let content_w = 268.0;
                        ui.set_min_width(content_w);
                        ui.set_max_width(content_w);
                        ui.allocate_ui_with_layout(
                            Vec2::new(content_w, 22.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new(title)
                                        .size(12.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if square_close_button(
                                        ui,
                                        22.0,
                                        TEXT_PRIMARY,
                                        BG_WIDGET,
                                        BORDER_WIDGET,
                                        BG_WIDGET_HOVER,
                                    )
                                    .clicked()
                                    {
                                        close_clicked = true;
                                    }
                                });
                            },
                        );
                        ui.add_space(6.0);
                        if render_hsv_palette(ui, rgb, content_w) {
                            changed = true;
                        }
                    });
            });
        if close_clicked {
            *open_picker = None;
        }
    }

    changed
}

/// Clean 2D Saturation/Value square + Hue bar without clipboard buttons.
fn render_hsv_palette(ui: &mut Ui, rgb: &mut [u8; 3], width: f32) -> bool {
    let mut changed = false;
    let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    let hsva = egui::ecolor::Hsva::from(color);
    let mut h = hsva.h;
    let mut s = hsva.s;
    let mut v = hsva.v;

    // 2D Saturation / Value square
    let sv_size = Vec2::new(width, 160.0);
    let (sv_rect, sv_resp) = ui.allocate_exact_size(sv_size, Sense::click_and_drag());
    let sv_resp = sv_resp.on_hover_cursor(CursorIcon::Crosshair);
    if sv_resp.is_pointer_button_down_on() {
        if let Some(pos) = sv_resp.interact_pointer_pos() {
            s = ((pos.x - sv_rect.left()) / sv_rect.width()).clamp(0.0, 1.0);
            v = (1.0 - (pos.y - sv_rect.top()) / sv_rect.height()).clamp(0.0, 1.0);
            changed = true;
        }
    }

    let painter = ui.painter();
    let nx = 24;
    let ny = 12;
    let mut mesh = egui::Mesh::default();
    for iy in 0..=ny {
        let fy = iy as f32 / ny as f32;
        let vv = 1.0 - fy;
        for ix in 0..=nx {
            let fx = ix as f32 / nx as f32;
            let c: Color32 = egui::ecolor::Hsva::new(h, fx, vv, 1.0).into();
            mesh.colored_vertex(
                Pos2::new(
                    sv_rect.left() + fx * sv_rect.width(),
                    sv_rect.top() + fy * sv_rect.height(),
                ),
                c,
            );
        }
    }
    let stride = (nx + 1) as u32;
    for iy in 0..ny as u32 {
        for ix in 0..nx as u32 {
            let a = iy * stride + ix;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, d, c);
        }
    }
    painter.add(mesh);
    painter.rect_stroke(
        sv_rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, BORDER_WIDGET),
        StrokeKind::Inside,
    );

    // SV indicator handle
    let handle_pos = Pos2::new(
        sv_rect.left() + s * sv_rect.width(),
        sv_rect.top() + (1.0 - v) * sv_rect.height(),
    );
    painter.circle_stroke(handle_pos, 5.5, Stroke::new(1.8_f32, Color32::WHITE));
    painter.circle_stroke(handle_pos, 6.8, Stroke::new(1.0_f32, Color32::BLACK));

    ui.add_space(8.0);

    // Hue bar
    let hue_size = Vec2::new(width, 16.0);
    let (hue_rect, hue_resp) = ui.allocate_exact_size(hue_size, Sense::click_and_drag());
    let hue_resp = hue_resp.on_hover_cursor(CursorIcon::PointingHand);
    if hue_resp.is_pointer_button_down_on() {
        if let Some(pos) = hue_resp.interact_pointer_pos() {
            h = ((pos.x - hue_rect.left()) / hue_rect.width()).clamp(0.0, 1.0);
            changed = true;
        }
    }

    let h_segs = 36;
    let painter = ui.painter();
    let mut h_mesh = egui::Mesh::default();
    for i in 0..=h_segs {
        let f = i as f32 / h_segs as f32;
        let x = hue_rect.left() + f * hue_rect.width();
        let c: Color32 = egui::ecolor::Hsva::new(f, 1.0, 1.0, 1.0).into();
        h_mesh.colored_vertex(Pos2::new(x, hue_rect.top()), c);
        h_mesh.colored_vertex(Pos2::new(x, hue_rect.bottom()), c);
    }
    for i in 0..h_segs as u32 {
        let a = i * 2;
        h_mesh.add_triangle(a, a + 2, a + 1);
        h_mesh.add_triangle(a + 2, a + 3, a + 1);
    }
    painter.add(h_mesh);
    painter.rect_stroke(
        hue_rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, BORDER_WIDGET),
        StrokeKind::Inside,
    );

    let hx = hue_rect.left() + h * hue_rect.width();
    let h_bar = Rect::from_center_size(Pos2::new(hx, hue_rect.center().y), Vec2::new(4.0, 18.0));
    painter.rect(
        h_bar,
        CornerRadius::same(1),
        Color32::WHITE,
        Stroke::new(1.0_f32, Color32::BLACK),
        StrokeKind::Outside,
    );

    if changed {
        let new_color: Color32 = egui::ecolor::Hsva::new(h, s, v, 1.0).into();
        *rgb = [new_color.r(), new_color.g(), new_color.b()];
    }

    ui.add_space(8.0);

    // Compact R / G / B sliders (no clipboard buttons)
    let channels: [(&str, Color32, usize); 3] = [
        ("R", Color32::from_rgb(0xF8, 0x71, 0x71), 0),
        ("G", Color32::from_rgb(0x4A, 0xDE, 0x80), 1),
        ("B", Color32::from_rgb(0x5B, 0xB8, 0xFF), 2),
    ];
    for (label, label_color, idx) in channels {
        ui.allocate_ui_with_layout(
            Vec2::new(width, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_sized(
                    [14.0, 18.0],
                    egui::Label::new(
                        RichText::new(label)
                            .size(11.0)
                            .strong()
                            .color(label_color),
                    )
                    .selectable(false),
                );
                let mut val = rgb[idx];
                ui.spacing_mut().slider_width = (width - 62.0).max(120.0);
                let s_resp = ui.add(
                    egui::Slider::new(&mut val, 0..=255)
                        .show_value(false)
                        .trailing_fill(true),
                );
                let v_resp = ui.add_sized(
                    [34.0, 18.0],
                    egui::DragValue::new(&mut val).range(0..=255).speed(1.0),
                );
                if s_resp.changed() || v_resp.changed() {
                    rgb[idx] = val;
                    changed = true;
                }
            },
        );
    }

    changed
}

fn tab_button(ui: &mut Ui, label: &str, selected: bool, width: f32) -> Response {
    let fill = if selected {
        ACCENT_FILL
    } else {
        Color32::TRANSPARENT
    };
    let text_color = if selected {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xA3, 0xA3, 0xA3)
    };
    ui.add_sized(
        [width, 24.0],
        egui::Button::new(RichText::new(label).size(11.5).color(text_color))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(3)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn seg_button(ui: &mut Ui, label: &str, selected: bool, width: f32) -> Response {
    let fill = if selected { ACCENT_FILL } else { BG_WIDGET };
    let border = if selected {
        ACCENT_BORDER
    } else {
        BORDER_WIDGET
    };
    let text_color = if selected {
        Color32::WHITE
    } else {
        TEXT_PRIMARY
    };
    ui.add_sized(
        [width, 25.0],
        egui::Button::new(RichText::new(label).size(11.0).color(text_color))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border))
            .corner_radius(CornerRadius::same(3)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

/// Custom `-` / text input / `+` stepper with no native spin buttons.
fn number_stepper(
    ui: &mut Ui,
    value: &mut i32,
    buf: &mut String,
    min: i32,
    max: i32,
    step: i32,
    input_w: f32,
) -> bool {
    let mut changed = false;
    let total_w = 20.0 + input_w + 20.0;
    Frame::new()
        .fill(BG_WIDGET)
        .stroke(Stroke::new(1.0_f32, BORDER_WIDGET))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(total_w, 22.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                let btn_fill = Color32::from_rgb(0x33, 0x33, 0x33);
                if ui
                    .add_sized(
                        [20.0, 22.0],
                        egui::Button::new(RichText::new("−").size(12.0).color(TEXT_PRIMARY))
                            .fill(btn_fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    *value = (*value - step).clamp(min, max);
                    *buf = value.to_string();
                    changed = true;
                }

                let edit_resp = ui.add_sized(
                    [input_w, 22.0],
                    egui::TextEdit::singleline(buf)
                        .frame(false)
                        .horizontal_align(Align::Center)
                        .font(FontId::proportional(11.5)),
                );
                if edit_resp.lost_focus() {
                    if let Ok(parsed) = buf.trim().parse::<i32>() {
                        let clamped = parsed.clamp(min, max);
                        if clamped != *value {
                            *value = clamped;
                            changed = true;
                        }
                    }
                    *buf = value.to_string();
                }

                if ui
                    .add_sized(
                        [20.0, 22.0],
                        egui::Button::new(RichText::new("+").size(12.0).color(TEXT_PRIMARY))
                            .fill(btn_fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    *value = (*value + step).clamp(min, max);
                    *buf = value.to_string();
                    changed = true;
                }
            },
            );
        });
    changed
}

/// Flat egui-mode toggle switch matching mockup.html.
fn toggle_switch(ui: &mut Ui, on: &mut bool) -> Response {
    let desired_size = Vec2::new(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let painter = ui.painter();
    let (bg, border) = if *on {
        (ACCENT_FILL, ACCENT_BORDER)
    } else {
        (BG_WIDGET, Color32::from_rgb(0x4A, 0x4A, 0x4A))
    };
    painter.rect(
        rect,
        CornerRadius::same(4),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let knob_x = if *on {
        rect.right() - 16.0
    } else {
        rect.left() + 3.0
    };
    let knob_rect = Rect::from_min_size(Pos2::new(knob_x, rect.top() + 3.0), Vec2::splat(14.0));
    let knob_color = if *on {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xBD, 0xBD, 0xBD)
    };
    painter.rect_filled(knob_rect, CornerRadius::same(2), knob_color);
    response
}

fn open_url(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = url;
    }
}

fn git_icon_button(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let bg = if hovered { BG_WIDGET_HOVER } else { BG_WIDGET };
    let border = if hovered {
        Color32::from_rgb(0x5A, 0x5A, 0x5A)
    } else {
        BORDER_PANEL
    };
    let fg = if hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xD4, 0xD4, 0xD4)
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(4),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    // Draw a crisp vector GitHub Invertocat mark centered in the button
    let c = rect.center();
    let s = 1.0_f32;
    // Outer white badge circle (GitHub mark style)
    painter.circle_filled(c, 8.2 * s, fg);
    // Cut out cat silhouette using button background color
    // Head
    painter.circle_filled(Pos2::new(c.x, c.y - 0.3 * s), 4.6 * s, bg);
    // Left & right pointed ears
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 4.1 * s, c.y - 1.8 * s),
            Pos2::new(c.x - 3.6 * s, c.y - 6.0 * s),
            Pos2::new(c.x - 1.2 * s, c.y - 4.0 * s),
        ],
        bg,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x + 4.1 * s, c.y - 1.8 * s),
            Pos2::new(c.x + 3.6 * s, c.y - 6.0 * s),
            Pos2::new(c.x + 1.2 * s, c.y - 4.0 * s),
        ],
        bg,
        Stroke::NONE,
    ));
    // Torso / shoulders going down to bottom of circle
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(c.x, c.y + 5.7 * s), Vec2::new(4.4 * s, 5.2 * s)),
        CornerRadius::same(1),
        bg,
    );
    // Small curled tail on the lower-left
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(c.x - 2.0 * s, c.y + 5.6 * s),
            Pos2::new(c.x - 3.8 * s, c.y + 5.3 * s),
            Pos2::new(c.x - 5.1 * s, c.y + 3.7 * s),
        ],
        Stroke::new(1.5 * s, bg),
    ));

    resp.on_hover_text(tooltip)
}

fn heart_icon_button(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let bg = if hovered {
        Color32::from_rgb(0x3E, 0x22, 0x28)
    } else {
        BG_WIDGET
    };
    let border = if hovered {
        Color32::from_rgb(0x9F, 0x3F, 0x4E)
    } else {
        BORDER_PANEL
    };
    let heart_color = if hovered {
        Color32::from_rgb(0xFB, 0x71, 0x85)
    } else {
        Color32::from_rgb(0xE1, 0x1D, 0x48)
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(4),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    // Draw a crisp concave vector heart using a triangle fan from center
    let c = rect.center();
    let scale = 0.44_f32;
    let steps = 40;
    let mut mesh = egui::Mesh::default();
    let center_pos = Pos2::new(c.x, c.y + 1.0);
    mesh.colored_vertex(center_pos, heart_color);
    for i in 0..steps {
        let t = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let x = 16.0 * t.sin().powi(3);
        let y = -(13.0 * t.cos()
            - 5.0 * (2.0 * t).cos()
            - 2.0 * (3.0 * t).cos()
            - (4.0 * t).cos());
        mesh.colored_vertex(Pos2::new(c.x + x * scale, c.y + y * scale + 0.5), heart_color);
    }
    for i in 0..steps as u32 {
        let a = 1 + i;
        let b = 1 + ((i + 1) % steps as u32);
        mesh.add_triangle(0, a, b);
    }
    painter.add(mesh);

    resp.on_hover_text(tooltip)
}

fn refresh_icon_button(ui: &mut Ui, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let bg = if hovered { BG_WIDGET_HOVER } else { BG_WIDGET };
    let border = if hovered {
        Color32::from_rgb(0x5A, 0x5A, 0x5A)
    } else {
        BORDER_PANEL
    };
    let icon_color = if hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xD4, 0xD4, 0xD4)
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(4),
        bg,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    // Draw a crisp circular clockwise refresh arrow with a filled triangle head
    let c = rect.center();
    let r = 6.0_f32;
    let stroke = Stroke::new(1.7_f32, icon_color);
    let start_deg: f32 = 15.0; // gap in top-right quadrant (-75°..15°)
    let end_deg: f32 = 315.0;
    let segments = 28;
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let deg = start_deg + (end_deg - start_deg) * (i as f32 / segments as f32);
        let rad = deg.to_radians();
        pts.push(Pos2::new(c.x + r * rad.cos(), c.y + r * rad.sin()));
    }
    painter.add(egui::Shape::line(pts, stroke));

    // Filled arrowhead at the end of the arc (end_deg), pointing along CW tangent
    let end_rad = end_deg.to_radians();
    let base = Pos2::new(c.x + r * end_rad.cos(), c.y + r * end_rad.sin());
    let tangent = Vec2::new(-end_rad.sin(), end_rad.cos()); // CW direction in screen coords
    let radial = Vec2::new(end_rad.cos(), end_rad.sin());
    let tip = base + tangent * 3.8;
    let wing1 = base - tangent * 1.4 + radial * 2.9;
    let wing2 = base - tangent * 1.4 - radial * 2.9;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, wing1, wing2],
        icon_color,
        Stroke::NONE,
    ));

    resp.on_hover_text(tooltip)
}
