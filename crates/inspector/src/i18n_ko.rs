//! 라벨 검수 전용 한국어 문자열 모음

pub struct KoStrings;

impl KoStrings {
    pub const APP_TITLE: &'static str = "VectorCraft 한국어판";
    pub const MODE_READONLY_BADGE: &'static str = "원본 보호: 원본 파일은 덮어쓰지 않고 _수정 새 파일로만 저장합니다.";

    pub const PANEL_ARTBOARDS: &'static str = "대지(아트보드) 목록";
    pub const PANEL_LAYERS: &'static str = "레이어 켜기/끄기";
    pub const MISSING_FONTS_TITLE: &'static str = "이 PC에 없는 글꼴이 포함되어 있습니다";
    pub const MISSING_FONTS_DESC: &'static str =
        "설치되지 않은 글꼴은 모양이 다르게 보일 수 있으므로 디자이너에게 윤곽선(아웃라인) 본을 확인하세요.";

    pub const TOOL_PAN_ZOOM: &'static str = "이동 / 확대·축소";
    pub const TOOL_RULER: &'static str = "mm 재기";
    pub const TOOL_INSPECT_OBJ: &'static str = "선택한 것 정보";
    pub const ZOOM_FIT: &'static str = "화면에 맞추기";
    pub const ZOOM_100: &'static str = "100% 실제 크기";
    pub const TEXT_OUTLINED: &'static str = "윤곽선(글자 아님)";
    pub const COLOR_CMYK: &'static str = "색상 모드: CMYK";
    pub const COLOR_RGB: &'static str = "색상 모드: RGB";

    pub const PANEL_MARKUP: &'static str = "교정 표시(마크업) 목록";
    pub const MARKUP_RECT: &'static str = "사각형 표시";
    pub const MARKUP_CIRCLE: &'static str = "원 표시";
    pub const MARKUP_ARROW: &'static str = "화살표 표시";
    pub const MARKUP_MEMO_PLACEHOLDER: &'static str = "고칠 내용을 입력하세요...";
    pub const MARKUP_SAVE: &'static str = "표시 저장 (.markup.json)";
    pub const MARKUP_EXPORT_PDF: &'static str = "검수본 PDF 내보내기";
    pub const MARKUP_EXPORT_PNG: &'static str = "검수본 PNG 내보내기";

    pub const TAB_SELECTION: &'static str = "선택한 것 정보";
    pub const TAB_SMALL_TEXT: &'static str = "기준보다 작은 글자 찾기(기본 6pt)";
    pub const TAB_COMPARE_REV: &'static str = "두 파일 차이 찾기";
    pub const COMPARE_OVERLAY: &'static str = "겹쳐 보기";
    pub const COMPARE_SIDE_BY_SIDE: &'static str = "나란히 보기";
    pub const TAB_TEXT_DIFF: &'static str = "문구 대조";
    pub const TEXT_DIFF_OUTLINE_WARN: &'static str =
        "윤곽선(아웃라인) 처리된 글자는 글자 비교에서 제외되며 모양·위치 차이로만 잡힙니다.";
    pub const SMALL_TEXT_LIMIT_LABEL: &'static str = "기준 크기:";
    pub const TAB_BARCODE: &'static str = "바코드 숫자 읽기";
    pub const TAB_EDIT: &'static str = "글자 고치기";
    pub const BARCODE_FAIL: &'static str = "바코드를 읽지 못했습니다 — 막대 여백이 부족하거나 해상도·대비가 낮습니다.";
    pub const BTN_PRINT_ACTUAL: &'static str = "100% 실제 크기 인쇄";

    pub const ERR_OPEN_FAILED: &'static str = "파일을 열 수 없습니다. PDF 호환 옵션으로 저장된 AI 파일인지 확인해 주세요.";
    pub const ERR_MARKUP_IO: &'static str = "표시 파일(.markup.json)을 읽거나 쓰는 중 오류가 발생했습니다.";
    pub const ERR_SAVE_FORMAT: &'static str = "저장할 수 있는 경로가 아닙니다 (.ai, .pdf, .vectorcraft 파일을 확인해 주세요).";
    pub const EDIT_OUTLINED: &'static str = "윤곽선(아웃라인) 처리된 객체라 글자를 직접 고칠 수 없습니다.";
}