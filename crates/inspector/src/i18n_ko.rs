//! 라벨 검수 전용 한국어 문자열 모음 (원본 i18n과 분리하여 upstream 충돌 방지)

pub struct KoStrings;

impl KoStrings {
    pub const APP_TITLE: &'static str = "VectorCraft 라벨 검수기 (읽기 전용)";
    pub const MODE_READONLY_BADGE: &'static str = "원본 보호 모드 (원본 AI·PDF 수정 안 함)";

    pub const PANEL_ARTBOARDS: &'static str = "대지(아트보드) 목록";
    pub const PANEL_LAYERS: &'static str = "레이어 켜기/끄기";
    pub const MISSING_FONTS_TITLE: &'static str = "PC에 없는 글꼴이 발견되었습니다";
    pub const MISSING_FONTS_DESC: &'static str =
        "아래 글꼴이 설치되어 있지 않아 모양이 다르게 보일 수 있습니다. 디자이너에게 아웃라인(윤곽선) 본을 요청하세요.";

    pub const TOOL_PAN_ZOOM: &'static str = "이동 / 확대·축소";
    pub const TOOL_RULER: &'static str = "자 도구 (mm 거리 측정)";
    pub const TOOL_INSPECT_OBJ: &'static str = "객체·글자 정보 확인";
    pub const ZOOM_FIT: &'static str = "화면 맞춤";
    pub const ZOOM_100: &'static str = "100% 실제 크기";
    pub const TEXT_OUTLINED: &'static str = "윤곽선(글자 아님)";
    pub const COLOR_CMYK: &'static str = "색상 모드: CMYK";
    pub const COLOR_RGB: &'static str = "색상 모드: RGB";

    pub const PANEL_MARKUP: &'static str = "교정 표시(마크업) 목록";
    pub const MARKUP_RECT: &'static str = "사각형 표시";
    pub const MARKUP_CIRCLE: &'static str = "원 표시";
    pub const MARKUP_ARROW: &'static str = "화살표 표시";
    pub const MARKUP_MEMO_PLACEHOLDER: &'static str = "고칠 내용을 한글로 입력하세요...";
    pub const MARKUP_SAVE: &'static str = "표시 저장 (.markup.json)";
    pub const MARKUP_EXPORT_PDF: &'static str = "검수본 PDF 내보내기";
    pub const MARKUP_EXPORT_PNG: &'static str = "검수본 PNG 내보내기";

    pub const TAB_COMPARE_REV: &'static str = "두 시안 비교";
    pub const COMPARE_OVERLAY: &'static str = "겹쳐 보기 (투명도 조절)";
    pub const COMPARE_SIDE_BY_SIDE: &'static str = "좌우 나란히 보기";
    pub const TAB_TEXT_DIFF: &'static str = "표시사항서 문구 대조";
    pub const TEXT_DIFF_OUTLINE_WARN: &'static str =
        "아웃라인(윤곽선) 처리된 글자는 문구 대조를 할 수 없습니다. 살아있는 텍스트만 대조합니다.";
    pub const TAB_SMALL_TEXT: &'static str = "작은 글자 표시";
    pub const SMALL_TEXT_LIMIT_LABEL: &'static str = "기준 글자 크기 (pt):";
    pub const TAB_BARCODE: &'static str = "바코드 확인";
    pub const BARCODE_FAIL: &'static str = "바코드를 읽지 못했습니다 (해상도나 여백을 확인해 주세요).";
    pub const BTN_PRINT_ACTUAL: &'static str = "100% 실제 크기 인쇄";

    pub const ERR_OPEN_FAILED: &'static str = "파일을 열 수 없습니다. PDF 호환 옵션으로 저장된 AI 파일인지 확인해 주세요.";
    pub const ERR_MARKUP_IO: &'static str = "표시 파일(.markup.json)을 읽거나 쓰는 중 오류가 발생했습니다.";
    pub const ERR_SAVE_FORMAT: &'static str = "원래 형식이 .ai 또는 .pdf인 파일만 새 파일로 저장할 수 있습니다.";
    pub const EDIT_OUTLINED: &'static str = "윤곽선(아웃라인) 처리된 객체라 글자를 수정할 수 없습니다.";
}
