//! Soyut sözdizim ağacının (AST) veri modelleri.
//!
//! Tip ve alan adları şartnamede verildiği biçimiyle korunmuştur.

/// Dilin temel tipleri; hepsi 31-bit sözcüğün bir dilimine oturur.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// 31-bit sözcük.
    Cell,
    /// 22-bit sabit alanı (I ve B biçimlerinin sabiti).
    Imm,
    /// 15-bit.
    Half,
    /// 7-bit ASCII karakter.
    Glyph,
    /// Sözcüğe paketlenmiş 4 adet 7-bit karakter.
    Pack,
    /// 15.16 sabit noktalı sayı.
    Fixed,
}

/// Adres diyarları: veri, kod ve çevre birimi pencereleri.
#[derive(Debug, Clone, PartialEq)]
pub enum Realm {
    Data,
    Code,
    Io,
}

/// İki işlenenli işleçler.
#[derive(Debug, Clone, PartialEq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
}

/// Tek işlenenli işleçler.
#[derive(Debug, Clone, PartialEq)]
pub enum UnaryOp {
    /// `-x`
    Neg,
    /// `~x`
    Not,
}

/// İfade düğümleri.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// `42`, `0x2A`, `0b101010`
    LiteralInt(u32),
    /// `'A'`
    LiteralGlyph(u8),
    /// `"TEXT"`
    LiteralPack(String),
    /// `x`
    Identifier(String),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    /// `expr as glyph`
    Cast {
        expr: Box<Expr>,
        target_type: Type,
    },
    /// `divmod(42, 5)`
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    /// `buf[i]`
    Index {
        target: String,
        index: Box<Expr>,
    },
    /// `@io[0xFE00]`
    RealmAccess {
        realm: Realm,
        offset: Box<Expr>,
    },
}

/// `~>` işlecinin sol taraftaki değeri akıtacağı hedef.
#[derive(Debug, Clone, PartialEq)]
pub enum FlowTarget {
    /// `0 ~> cell x`
    Declare { var_type: Type, name: String },
    /// `x + 1 ~> x`
    Assign(String),
    /// `val ~> buf[i]`
    IndexAssign { target: String, index: Box<Expr> },
    /// `func() ~> (cell a, cell b)`
    MultiDeclare(Vec<(Type, String)>),
}

/// Deyim düğümleri.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// `expr ~> target`
    FlowAssign { expr: Expr, target: FlowTarget },
    /// `@io[UART_TX] <~ expr`
    IoOut { reg: Expr, value: Expr },
    /// `alloc buf[size] in @data`
    Alloc {
        name: String,
        size: Expr,
        realm: Realm,
    },
    /// `loop cond => stmts [: end :]`
    Loop { condition: Expr, body: Vec<Stmt> },
    /// `guard cond else => stmts [: end :]`
    Guard {
        condition: Expr,
        else_body: Vec<Stmt>,
    },
    /// `yield (a, b, ...)`
    Yield(Vec<Expr>),
    /// Değeri kullanılmayan çağrı veya yan etki.
    Expression(Expr),
    /// `panic("error")`
    Panic(String),
}

/// Bir parametre veya dönüş değeri.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub var_type: Type,
}

/// `flow` tanımı.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowDef {
    pub name: String,
    pub params: Vec<Param>,
    pub returns: Vec<Param>,
    pub body: Vec<Stmt>,
}

/// `entry` tanımı.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryDef {
    pub name: String,
    pub body: Vec<Stmt>,
}

/// `kesme <vektor>` tanımı: donanım kesmesinin yordamı.
///
/// `flow`dan üç noktada ayrılır ve üçü de donanımdan gelir:
///
/// 1. `DON` ile değil `KDON` ile biter — dönüş adresi dönüş yığınında değil,
///    kesme çerçevesindedir.
/// 2. Çağrılamaz; parametresi, dönüşü ve `yield`'i yoktur. Tek çağıranı
///    donanımdır.
/// 3. `@data` etkinleştirme çerçevesi **açamaz**. Prolog kesilen görevin
///    çerçeve yığınına biner ama `KDON`'dan önce epilog çalışmaz; açılan
///    çerçeve sonsuza dek sızardı. Yerelleri pencereye sığmayan bir yordam
///    bu yüzden derleme hatasıdır — işi ayrı bir `flow`a taşımak gerekir.
#[derive(Debug, Clone, PartialEq)]
pub struct KesmeDef {
    /// Vektör numarası (0..=255).
    pub vektor: u32,
    pub body: Vec<Stmt>,
}

/// Program düzeyindeki bildirimler.
#[derive(Debug, Clone, PartialEq)]
pub enum Decl {
    Flow(FlowDef),
    Entry(EntryDef),
    Kesme(KesmeDef),
}

/// Bir kaynak dosyanın tamamı.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub declarations: Vec<Decl>,
}
