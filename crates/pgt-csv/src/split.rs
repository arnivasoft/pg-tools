//! Bölücü: PG CSV kayıt/alan sınırları, izdüşüm ve sayım (Plan 33a Karar 4–6; Task 2).
//!
//! Kurallar PG'nin `CopyReadLineText` + `CopyReadAttributesCSV` yolunun yazıya dökülmüş hâlidir (spec §3.2):
//! - Tırnak dışında `d` alanı, `\n` ve `\r` kaydı bitirir (`\r\n` tek sondur); `q` alanın **her yerinde** tırnak açar.
//! - Tırnak içinde `e ≠ q` ise `e` yalnız `q`/`e` önünde kaçıştır (iki bayt da veridir), aksi düz veridir;
//!   `q` (e = q iken ardından `q` gelmiyorsa) tırnağı kapatır. CR/LF veridir.
//! - Tek baytlık ileri bakış (`QuotedEsc`, `QuotedQuote`, `AfterCr`) durum olarak taşınır; parça sınırı sonucu
//!   değiştirmez.
//!
//! Bölücü kayıt biriktirmez. Kayıt kuralları (K, boş satır, başlık) `RecordRules`'tadır ve önizleme, izdüşüm ve
//! sayım ziyaretçilerinin hepsi onu kullanır. Bu dosya günlük yazmaz (Karar 19).

use crate::model::{CsvEncoding, CsvFormat};

/// Dosya okuma tamponu (Karar 5).
pub(crate) const READ_BUF: usize = 256 * 1024;
/// Okunan parçanın bölücüye verildiği dilim boyu.
pub(crate) const IN_SLICE: usize = 64 * 1024;
/// Her dilimden sonra `out` bu boyu aştıysa gönderilir.
pub(crate) const FLUSH_AT: usize = 128 * 1024;
/// `out`'un hiçbir dilimden sonra aşmadığı üst sınır: dilim başına çıkış artışı en çok `2 × IN_SLICE`'tır.
pub(crate) const OUT_MAX: usize = 256 * 1024;
/// Hatalı kaydın toplanan ham baytları için üst sınır.
pub(crate) const RAW_MAX: usize = 4096;

/// Alan sayısı uyuşmazlığı iletisi (spec §3.2); `{R}`, `{L}`, `{K}`, `{M}` sayılarla doldurulur.
pub(crate) const SHAPE_FIELDS_MSG: &str = "Kayıt {R} (satır {L}): {K} alan bekleniyordu, {M} bulundu.";
/// Dosya sonunda kapanmamış tırnak iletisi (spec §3.2).
pub(crate) const SHAPE_UNTERMINATED_MSG: &str = "Kayıt {R} (satır {L}'de başlayan) kapanmamış tırnakla bitiyor.";

/// Ayırıcı, tırnak ve kaçış baytları (doğrulanmış `CsvFormat`'tan).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dialect {
    pub d: u8,
    pub q: u8,
    pub e: u8,
}

impl Dialect {
    /// Doğrulanmış biçimden (tek baytlık seçenekler). Boş kaçış PG'deki gibi tırnağa eşittir.
    pub fn from_format(f: &CsvFormat) -> Self {
        let first = |s: &str, dflt: u8| s.as_bytes().first().copied().unwrap_or(dflt);
        let q = first(&f.quote, b'"');
        Dialect { d: first(&f.delimiter, b','), q, e: first(&f.escape, q) }
    }
}

/// Bölücünün çağırdığı ziyaretçi. Çağrı sırası her kayıt için: her alan için sıfır ya da daha çok `bytes`, sonra
/// `field_end`; en sonda `record_end`.
pub(crate) trait Visitor {
    /// Alanın ham içerik parçası: tırnak ve kaçış baytları dahil, ayırıcı ve tırnak dışı satır sonu hariç.
    fn bytes(&mut self, field: u32, data: &[u8]);
    fn field_end(&mut self, field: u32, quoted: bool);
    fn record_end(&mut self, r: &RecordEnd);
}

/// Biten kayıt. `empty` = tek alan, 0 bayt, tırnaksız (tamamen boş fiziksel satır).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordEnd {
    pub fields: u32,
    pub start_line: u64,
    pub empty: bool,
}

/// Dosya sonunda kapanmamış tırnak; kaydın başladığı fiziksel satır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unterminated {
    pub start_line: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Alanın başı (henüz bayt yok).
    FieldStart,
    Unquoted,
    Quoted,
    /// Tırnak içinde `e` görüldü (`e ≠ q`); sonraki bayt `q`/`e` ise kaçıştır.
    QuotedEsc,
    /// Tırnak içinde `q` görüldü (`e = q`); sonraki bayt `q` ise çift tırnak verisidir, değilse tırnak kapandı.
    QuotedQuote,
    /// Kayıt `\r` ile bitti; ardından gelen `\n` yutulur.
    AfterCr,
}

/// Bir baytın bölücüdeki anlamı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Raw,
    Delim,
    Eol,
    /// `\r`'den sonraki `\n`.
    Swallow,
}

/// PG uyumlu akışlı CSV bölücü. Kayıt biriktirmez; baytları ziyaretçiye dilim olarak verir.
pub(crate) struct Splitter {
    dia: Dialect,
    state: State,
    field: u32,
    quoted: bool,
    has_bytes: bool,
    in_record: bool,
    start_line: u64,
    line: u64,
    prev_cr: bool,
}

impl Splitter {
    pub fn new(d: Dialect) -> Self {
        Splitter {
            dia: d,
            state: State::FieldStart,
            field: 0,
            quoted: false,
            has_bytes: false,
            in_record: false,
            start_line: 1,
            line: 1,
            prev_cr: false,
        }
    }

    /// Sıradaki baytın 1 tabanlı fiziksel satırı. Tırnak içinde de `\n` ve ardından `\n` gelmeyen `\r` sayılır.
    /// Yalnız testler okur (satır numarası kayıt sonunda `RecordEnd.start_line` ile gelir).
    #[cfg(test)]
    pub fn line(&self) -> u64 {
        self.line
    }

    /// Durum makinesinin tek adımı. İleri bakış durumları baytı kendi durumlarına göre yeniden işler.
    fn step(&mut self, b: u8) -> Act {
        let Dialect { d, q, e } = self.dia;
        loop {
            match self.state {
                State::FieldStart | State::Unquoted => {
                    if b == b'\n' {
                        self.state = State::FieldStart;
                        return Act::Eol;
                    }
                    if b == b'\r' {
                        self.state = State::AfterCr;
                        return Act::Eol;
                    }
                    if b == d {
                        self.state = State::FieldStart;
                        return Act::Delim;
                    }
                    if b == q {
                        // PG: tırnak yalnız alan başında değil, alanın her yerinde açılır.
                        self.quoted = true;
                        self.state = State::Quoted;
                    } else {
                        self.state = State::Unquoted;
                    }
                    return Act::Raw;
                }
                State::Quoted => {
                    if e != q && b == e {
                        self.state = State::QuotedEsc;
                    } else if b == q {
                        self.state = if e == q { State::QuotedQuote } else { State::Unquoted };
                    }
                    return Act::Raw;
                }
                State::QuotedEsc => {
                    self.state = State::Quoted;
                    if b == q || b == e {
                        return Act::Raw;
                    }
                    // `e` düz veriydi; bayt tırnak içi kurallarla işlenir.
                }
                State::QuotedQuote => {
                    if b == q {
                        self.state = State::Quoted;
                        return Act::Raw;
                    }
                    // Tırnak kapandı; bayt tırnak dışı kurallarla işlenir.
                    self.state = State::Unquoted;
                }
                State::AfterCr => {
                    self.state = State::FieldStart;
                    if b == b'\n' {
                        return Act::Swallow;
                    }
                }
            }
        }
    }

    fn end_record(&mut self, v: &mut impl Visitor) {
        // Sayaçlar doymalıdır: 4 G ayırıcılı tek kayıt taşma yerine `u32::MAX` alan bildirir (alan sayısı hatası).
        let r = RecordEnd {
            fields: self.field.saturating_add(1),
            start_line: self.start_line,
            empty: self.field == 0 && !self.has_bytes,
        };
        v.record_end(&r);
        self.field = 0;
        self.quoted = false;
        self.has_bytes = false;
        self.in_record = false;
    }

    /// Bir parçayı işler. Ham baytlar ayırıcılar arasındaki kesintisiz dilimler olarak verilir.
    pub fn feed(&mut self, input: &[u8], v: &mut impl Visitor) {
        let mut run = 0;
        for (i, &b) in input.iter().enumerate() {
            let act = self.step(b);
            if act != Act::Swallow && !self.in_record {
                self.in_record = true;
                self.start_line = self.line;
            }
            match act {
                Act::Raw => self.has_bytes = true,
                Act::Swallow => run = i + 1,
                Act::Delim | Act::Eol => {
                    if run < i {
                        v.bytes(self.field, &input[run..i]);
                    }
                    run = i + 1;
                    v.field_end(self.field, self.quoted);
                    if act == Act::Delim {
                        self.field = self.field.saturating_add(1);
                        self.quoted = false;
                        self.has_bytes = false;
                    } else {
                        self.end_record(v);
                    }
                }
            }
            if b == b'\r' || (b == b'\n' && !self.prev_cr) {
                self.line += 1;
            }
            self.prev_cr = b == b'\r';
        }
        if run < input.len() {
            v.bytes(self.field, &input[run..]);
        }
    }

    /// Dosya sonu: satır sonsuz son kaydı bitirir. Tırnak açıksa `Unterminated` döner ve kayıt bildirilmez.
    pub fn finish(&mut self, v: &mut impl Visitor) -> Result<(), Unterminated> {
        if matches!(self.state, State::Quoted | State::QuotedEsc) {
            return Err(Unterminated { start_line: self.start_line });
        }
        if self.in_record {
            v.field_end(self.field, self.quoted);
            self.end_record(v);
        }
        self.state = State::FieldStart;
        Ok(())
    }
}

/// Kayıt kuralının hükmü. `record` gönderilen veri kaydının 1 tabanlı sırasıdır (Karar 6); başlığınki 0'dır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordVerdict {
    Header,
    /// `K > 1` iken atlanan boş satır.
    Skip,
    Data { record: u64 },
    Shape { record: u64, expected: u32, found: u32 },
}

/// K, başlık ve boş satır kuralları (spec §3.2, Karar 4 ve 6). Önizleme, izdüşüm ve sayım aynı kuralı kullanır.
pub(crate) struct RecordRules {
    /// Başlık kaydı henüz görülmedi.
    header: bool,
    k: Option<u32>,
    /// Veri kaydı sayısı; alan sayısı uyuşmayan kayıt da bir veri kaydıdır ve sayılır.
    sent: u64,
    empty_skipped: u32,
}

impl RecordRules {
    /// `k_hint` (izdüşümde eşleme uzunluğu) verilirse ilk kayıt da ona göre denetlenir.
    pub fn new(header: bool, k_hint: Option<u32>) -> Self {
        RecordRules { header, k: k_hint, sent: 0, empty_skipped: 0 }
    }

    pub fn judge(&mut self, r: &RecordEnd) -> RecordVerdict {
        if self.header {
            self.header = false;
            return match self.k {
                Some(k) if k != r.fields => RecordVerdict::Shape { record: 0, expected: k, found: r.fields },
                _ => {
                    self.k = Some(r.fields);
                    RecordVerdict::Header
                }
            };
        }
        // K ilk kayıttan alınır; ilk kayıt boş satırsa K = 1 (tek boş tırnaksız alan).
        let k = *self.k.get_or_insert(r.fields);
        if r.empty && k > 1 {
            self.empty_skipped = self.empty_skipped.saturating_add(1);
            return RecordVerdict::Skip;
        }
        self.sent += 1;
        if r.fields == k {
            RecordVerdict::Data { record: self.sent }
        } else {
            RecordVerdict::Shape { record: self.sent, expected: k, found: r.fields }
        }
    }

    /// Sıradaki kayıt başlıksa `true`.
    pub fn header_pending(&self) -> bool {
        self.header
    }

    /// Henüz bitmemiş kaydın numarası (başlık 0); kapanmamış tırnak hatası için.
    pub fn next_record(&self) -> u64 {
        if self.header { 0 } else { self.sent + 1 }
    }

    pub fn k(&self) -> Option<u32> {
        self.k
    }

    pub fn sent(&self) -> u64 {
        self.sent
    }

    pub fn empty_skipped(&self) -> u32 {
        self.empty_skipped
    }
}

/// `csv_shape` hatasının türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShapeKind {
    Fields { expected: u32, found: u32 },
    Unterminated,
}

/// İstemcide yakalanan biçim hatası; ileti yalnız sayı içerir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShapeFailure {
    pub record: u64,
    pub line: u64,
    pub kind: ShapeKind,
}

impl ShapeFailure {
    pub fn message(&self) -> String {
        let base = match self.kind {
            ShapeKind::Fields { expected, found } => SHAPE_FIELDS_MSG
                .replace("{K}", &expected.to_string())
                .replace("{M}", &found.to_string()),
            ShapeKind::Unterminated => SHAPE_UNTERMINATED_MSG.to_string(),
        };
        base.replace("{R}", &self.record.to_string()).replace("{L}", &self.line.to_string())
    }
}

/// `\.` korumasının durumu (yalnız tam bir seçili alan varken). Koruma biçimi, girdinin her baytı için en çok iki
/// bayt olacak biçimde önden yazılır (`at` = alanın `out`'taki başı); alan `\.` çıkmazsa geri alınır. Böylece dilim
/// başına çıkış artışı `2 × IN_SLICE`'ı aşmaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Guard {
    /// Alanın baytı henüz gelmedi.
    Fresh,
    /// `\` geldi; `out[at..]` koruma biçiminin ilk 2 baytıdır.
    Bs { at: usize },
    /// `\.` geldi; `out[at..]` koruma biçiminin ilk 4 baytıdır.
    BsDot { at: usize },
    /// Karar verildi; baytlar doğrudan yazılır.
    Off,
}

/// İzdüşüm (yükleme) ziyaretçisi: seçili alanların ham baytlarını değiştirmeden `out`'a yazar (Karar 5).
pub(crate) struct Projector {
    d: Dialect,
    selected: Vec<bool>,
    /// Tam bir seçili alan var: `\.` koruması uygulanır.
    single: bool,
    /// `quote_raw(b"\\.")`.
    dot_form: Vec<u8>,
    out: Vec<u8>,
    rules: RecordRules,
    /// Bu kayıtta yazılmaya başlanan seçili alan.
    open: Option<u32>,
    /// Bu kayıtta başlanan seçili alan sayısı (ayırıcı için).
    started: u32,
    guard: Guard,
    written: u64,
    error: Option<ShapeFailure>,
}

impl Projector {
    /// `selected[i]`: i'nci CSV alanı yüklenir. Uzunluk K'dir ve ilk kayıt (başlık dahil) ona göre denetlenir.
    pub fn new(d: Dialect, header: bool, selected: Vec<bool>) -> Self {
        let k = u32::try_from(selected.len()).unwrap_or(u32::MAX);
        let single = selected.iter().filter(|s| **s).count() == 1;
        Projector {
            d,
            selected,
            single,
            dot_form: quote_raw(b"\\.", &d),
            out: Vec::new(),
            rules: RecordRules::new(header, Some(k)),
            open: None,
            started: 0,
            guard: Guard::Fresh,
            written: 0,
            error: None,
        }
    }

    /// Gönderilecek baytları alır. Henüz karar verilmemiş `\.` koruma öneki `out`'ta kalır.
    pub fn take_out(&mut self) -> Vec<u8> {
        match self.guard {
            Guard::Bs { at } | Guard::BsDot { at } => {
                let tail = self.out.split_off(at);
                self.guard = match self.guard {
                    Guard::Bs { .. } => Guard::Bs { at: 0 },
                    _ => Guard::BsDot { at: 0 },
                };
                std::mem::replace(&mut self.out, tail)
            }
            _ => std::mem::take(&mut self.out),
        }
    }

    pub fn out_len(&self) -> usize {
        self.out.len()
    }

    /// İzdüşümün lehçesi (`pump` aynı lehçeyle bölücü kurar).
    pub fn dialect(&self) -> Dialect {
        self.d
    }

    /// Tamamı yazılmış (gönderilen) veri kaydı sayısı.
    pub fn records(&self) -> u64 {
        self.written
    }

    pub fn error(&self) -> Option<ShapeFailure> {
        self.error
    }

    /// Yalnız testler okur (özet boş satır sayısı taşımaz).
    #[cfg(test)]
    pub fn empty_skipped(&self) -> u32 {
        self.rules.empty_skipped()
    }

    /// Dosya sonu: bölücüyü bitirir; kapanmamış tırnak `error`'a yazılır.
    pub fn finish(&mut self, s: &mut Splitter) {
        if self.error.is_some() {
            return;
        }
        if let Err(u) = s.finish(self)
            && self.error.is_none()
        {
            let record = self.rules.next_record();
            self.error = Some(ShapeFailure { record, line: u.start_line, kind: ShapeKind::Unterminated });
        }
    }

    fn is_selected(&self, field: u32) -> bool {
        self.selected.get(field as usize).copied().unwrap_or(false)
    }

    fn start(&mut self, field: u32) {
        if self.open != Some(field) {
            if self.started > 0 {
                self.out.push(self.d.d);
            }
            self.started = self.started.saturating_add(1);
            self.open = Some(field);
        }
    }

    fn revoke(&mut self, at: usize, held: &[u8]) {
        self.out.truncate(at);
        self.out.extend_from_slice(held);
        self.guard = Guard::Off;
    }

    fn guarded_bytes(&mut self, mut data: &[u8]) {
        while let Some(&b) = data.first() {
            match self.guard {
                Guard::Off => {
                    self.out.extend_from_slice(data);
                    return;
                }
                Guard::Fresh if b == b'\\' => {
                    let at = self.out.len();
                    self.out.extend_from_slice(&self.dot_form[..2]);
                    self.guard = Guard::Bs { at };
                    data = &data[1..];
                }
                Guard::Fresh => self.guard = Guard::Off,
                Guard::Bs { at } if b == b'.' => {
                    self.out.extend_from_slice(&self.dot_form[2..4]);
                    self.guard = Guard::BsDot { at };
                    data = &data[1..];
                }
                Guard::Bs { at } => self.revoke(at, b"\\"),
                Guard::BsDot { at } => self.revoke(at, b"\\."),
            }
        }
    }
}

impl Visitor for Projector {
    fn bytes(&mut self, field: u32, data: &[u8]) {
        if self.error.is_some() || self.rules.header_pending() || !self.is_selected(field) {
            return;
        }
        self.start(field);
        if self.single {
            self.guarded_bytes(data);
        } else {
            self.out.extend_from_slice(data);
        }
    }

    fn field_end(&mut self, field: u32, quoted: bool) {
        if self.error.is_some() || self.rules.header_pending() || !self.is_selected(field) {
            return;
        }
        self.start(field);
        if self.single {
            match self.guard {
                // Tırnaksız tam `\.`: koruma biçimi tamamlanır (`"\."`; değer aynıdır).
                Guard::BsDot { .. } if !quoted => {
                    self.out.extend_from_slice(&self.dot_form[4..]);
                    self.guard = Guard::Off;
                }
                Guard::Bs { at } => self.revoke(at, b"\\"),
                Guard::BsDot { at } => self.revoke(at, b"\\."),
                _ => {}
            }
        }
        self.open = None;
    }

    fn record_end(&mut self, r: &RecordEnd) {
        if self.error.is_some() {
            return;
        }
        match self.rules.judge(r) {
            RecordVerdict::Header | RecordVerdict::Skip => {}
            RecordVerdict::Data { .. } => {
                self.out.push(b'\n');
                self.written += 1;
            }
            RecordVerdict::Shape { record, expected, found } => {
                self.error =
                    Some(ShapeFailure { record, line: r.start_line, kind: ShapeKind::Fields { expected, found } });
            }
        }
        self.open = None;
        self.started = 0;
        self.guard = Guard::Fresh;
    }
}

/// Sayımın bulduğu hedef kaydı. `raw` kaydın ham baytlarıdır (ayırıcılar dahil, satır sonu hariç; en çok
/// `RAW_MAX`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundRecord {
    pub record: u64,
    pub line: u64,
    pub raw: Vec<u8>,
    pub truncated: bool,
}

/// Sayım/arama ziyaretçisi: yalnız kayıt ve satır sayar; isteğe bağlı hedef kayıt (`RecordRules` numarası) için ham
/// baytları en çok `RAW_MAX` toplar (yeniden tarama, dışa aktarma sayımı).
pub(crate) struct Counter {
    d: u8,
    rules: RecordRules,
    /// Bölücünün bitirdiği tüm kayıtlar (yalnız testler okur).
    #[cfg(test)]
    records: u64,
    target: Option<u64>,
    buf: Vec<u8>,
    truncated: bool,
    /// Ham baytı toplanan son alan (ayırıcıları yeniden koymak için).
    cur: u32,
    found: Option<FoundRecord>,
}

impl Counter {
    /// `k_hint` izdüşümdeki gibi K'yi baştan kurar (yeniden taramada eşleme uzunluğu, dışa aktarmada kolon sayısı);
    /// böylece numaralandırma izdüşümünkiyle aynıdır. `None` ise K ilk kayıttan alınır.
    pub fn new(d: Dialect, header: bool, k_hint: Option<u32>, target: Option<u64>) -> Self {
        Counter {
            d: d.d,
            rules: RecordRules::new(header, k_hint),
            #[cfg(test)]
            records: 0,
            target,
            buf: Vec::new(),
            truncated: false,
            cur: 0,
            found: None,
        }
    }

    /// Bölücünün bitirdiği tüm kayıtlar (başlık ve boş satırlar dahil).
    /// Yalnız testler kullanır (dışa aktarma `sent` ile sayar).
    #[cfg(test)]
    pub fn records(&self) -> u64 {
        self.records
    }

    /// Veri kaydı sayısı (`RecordRules`; dışa aktarma sayımı).
    pub fn sent(&self) -> u64 {
        self.rules.sent()
    }

    pub fn found(&self) -> Option<&FoundRecord> {
        self.found.as_ref()
    }

    pub fn take_found(&mut self) -> Option<FoundRecord> {
        self.found.take()
    }

    /// Dosya sonu. Hedef, kapanmamış tırnakla biten kayıtsa o ana dek toplanan baytlarla bulunur.
    pub fn finish(&mut self, s: &mut Splitter) -> Result<(), Unterminated> {
        let res = s.finish(self);
        if let Err(u) = res
            && self.collecting()
            && self.target == Some(self.rules.next_record())
        {
            self.found = Some(FoundRecord {
                record: self.rules.next_record(),
                line: u.start_line,
                raw: std::mem::take(&mut self.buf),
                truncated: self.truncated,
            });
        }
        res
    }

    fn collecting(&self) -> bool {
        self.target.is_some() && self.found.is_none()
    }

    fn push_capped(&mut self, data: &[u8]) {
        let room = RAW_MAX - self.buf.len();
        if data.len() > room {
            self.truncated = true;
        }
        self.buf.extend_from_slice(&data[..data.len().min(room)]);
    }

    fn seek(&mut self, field: u32) {
        while self.cur < field {
            self.push_capped(&[self.d]);
            self.cur = self.cur.saturating_add(1);
        }
    }
}

impl Visitor for Counter {
    fn bytes(&mut self, field: u32, data: &[u8]) {
        if self.collecting() {
            self.seek(field);
            self.push_capped(data);
        }
    }

    fn field_end(&mut self, field: u32, _quoted: bool) {
        if self.collecting() {
            self.seek(field);
        }
    }

    fn record_end(&mut self, r: &RecordEnd) {
        #[cfg(test)]
        {
            self.records += 1;
        }
        let number = match self.rules.judge(r) {
            RecordVerdict::Header => Some(0),
            RecordVerdict::Skip => None,
            RecordVerdict::Data { record } | RecordVerdict::Shape { record, .. } => Some(record),
        };
        if self.collecting() && number.is_some() && number == self.target {
            self.found = Some(FoundRecord {
                record: number.unwrap_or_default(),
                line: r.start_line,
                raw: std::mem::take(&mut self.buf),
                truncated: self.truncated,
            });
        }
        self.buf.clear();
        self.truncated = false;
        self.cur = 0;
    }
}

/// Ham baytları tırnaklı alan olarak yazar: `q`, her `q`/`e` baytının önüne `e`, `q`. Örnek: `e = '.'` için `\.` →
/// `"\.."`.
pub(crate) fn quote_raw(raw: &[u8], d: &Dialect) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + 2);
    out.push(d.q);
    for &b in raw {
        if b == d.q || b == d.e {
            out.push(d.e);
        }
        out.push(b);
    }
    out.push(d.q);
    out
}

/// PG değer çözümünün taklidi (önizleme): tırnaklar kaldırılır, tırnak içinde `e` + (`q`|`e`) tek bayta çözülür.
pub(crate) fn unquote(raw: &[u8], d: &Dialect) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut in_quote = false;
    let mut i = 0;
    while i < raw.len() {
        let c = raw[i];
        i += 1;
        if !in_quote {
            if c == d.q {
                in_quote = true;
            } else {
                out.push(c);
            }
            continue;
        }
        // Kaçış denetimi tırnaktan önce gelir: `e = q` iken `""` böyle çözülür (PG ile aynı sıra).
        if c == d.e && i < raw.len() && (raw[i] == d.e || raw[i] == d.q) {
            out.push(raw[i]);
            i += 1;
        } else if c == d.q {
            in_quote = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// Dosya başındaki UTF-8 BOM: `(bom var mı, atlanacak bayt)`. Yalnız `Utf8` iken atlanır; bayrak her kodlamada
/// raporlanır (ön yüz `bom && encoding != UTF8` iken uyarır).
pub(crate) fn strip_bom(head: &[u8], enc: CsvEncoding) -> (bool, usize) {
    let bom = head.starts_with(&[0xEF, 0xBB, 0xBF]);
    (bom, if bom && enc == CsvEncoding::Utf8 { 3 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STD: Dialect = Dialect { d: b',', q: b'"', e: b'"' };
    const BS: Dialect = Dialect { d: b',', q: b'"', e: b'\\' };
    const SQ: Dialect = Dialect { d: b'\\', q: b'\'', e: b'\'' };
    const TAB: Dialect = Dialect { d: b'\t', q: b'"', e: b'"' };
    const DOTE: Dialect = Dialect { d: b',', q: b'"', e: b'.' };

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Rec {
        fields: Vec<(Vec<u8>, bool)>,
        start_line: u64,
        empty: bool,
    }

    /// Kayıt ziyaretçisi: alanların ham baytlarını, `quoted` bayraklarını ve `start_line`'ı toplar.
    #[derive(Default)]
    struct Collect {
        cur: Vec<u8>,
        fields: Vec<(Vec<u8>, bool)>,
        recs: Vec<Rec>,
    }

    impl Visitor for Collect {
        fn bytes(&mut self, field: u32, data: &[u8]) {
            assert_eq!(field as usize, self.fields.len());
            self.cur.extend_from_slice(data);
        }
        fn field_end(&mut self, field: u32, quoted: bool) {
            assert_eq!(field as usize, self.fields.len());
            self.fields.push((std::mem::take(&mut self.cur), quoted));
        }
        fn record_end(&mut self, r: &RecordEnd) {
            let fields = std::mem::take(&mut self.fields);
            assert_eq!(r.fields as usize, fields.len());
            assert_eq!(r.empty, fields.len() == 1 && fields[0].0.is_empty() && !fields[0].1);
            self.recs.push(Rec { fields, start_line: r.start_line, empty: r.empty });
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    struct Split {
        recs: Vec<Rec>,
        line: u64,
        finish: Result<(), Unterminated>,
    }

    fn parts<'a>(input: &'a [u8], cuts: &[usize]) -> Vec<&'a [u8]> {
        let mut out = Vec::new();
        let mut from = 0;
        for &c in cuts {
            out.push(&input[from..c]);
            from = c;
        }
        out.push(&input[from..]);
        out
    }

    fn split(input: &[u8], d: Dialect, cuts: &[usize]) -> Split {
        let mut s = Splitter::new(d);
        let mut c = Collect::default();
        for p in parts(input, cuts) {
            s.feed(p, &mut c);
        }
        let finish = s.finish(&mut c);
        Split { recs: c.recs, line: s.line(), finish }
    }

    fn one(input: &[u8], d: Dialect) -> Split {
        split(input, d, &[])
    }

    fn rows(sp: &Split) -> Vec<Vec<(String, bool)>> {
        sp.recs
            .iter()
            .map(|r| r.fields.iter().map(|(b, q)| (String::from_utf8_lossy(b).into_owned(), *q)).collect())
            .collect()
    }

    fn exp(rows: &[&[(&str, bool)]]) -> Vec<Vec<(String, bool)>> {
        rows.iter().map(|r| r.iter().map(|(s, q)| (s.to_string(), *q)).collect()).collect()
    }

    fn starts(sp: &Split) -> Vec<u64> {
        sp.recs.iter().map(|r| r.start_line).collect()
    }

    fn uq(raw: &str, d: &Dialect) -> String {
        String::from_utf8(unquote(raw.as_bytes(), d)).unwrap()
    }

    struct Judge {
        rules: RecordRules,
        out: Vec<RecordVerdict>,
    }

    impl Visitor for Judge {
        fn bytes(&mut self, _: u32, _: &[u8]) {}
        fn field_end(&mut self, _: u32, _: bool) {}
        fn record_end(&mut self, r: &RecordEnd) {
            let v = self.rules.judge(r);
            self.out.push(v);
        }
    }

    fn judge(input: &[u8], header: bool, hint: Option<u32>) -> Judge {
        let mut s = Splitter::new(STD);
        let mut j = Judge { rules: RecordRules::new(header, hint), out: Vec::new() };
        s.feed(input, &mut j);
        s.finish(&mut j).unwrap();
        j
    }

    /// İzdüşüm: parçalara bölerek besler, her parçadan sonra `take_out` yapar ve çıkışları birleştirir.
    fn project(input: &[u8], d: Dialect, header: bool, selected: &[bool], cuts: &[usize]) -> (Vec<u8>, Projector) {
        let mut s = Splitter::new(d);
        let mut p = Projector::new(d, header, selected.to_vec());
        let mut out = Vec::new();
        for part in parts(input, cuts) {
            s.feed(part, &mut p);
            out.extend(p.take_out());
        }
        p.finish(&mut s);
        out.extend(p.take_out());
        (out, p)
    }

    fn proj(input: &[u8], d: Dialect, selected: &[bool]) -> Vec<u8> {
        project(input, d, false, selected, &[]).0
    }

    fn data(record: u64) -> RecordVerdict {
        RecordVerdict::Data { record }
    }

    // --- RFC 4180 tabanı ---

    #[test]
    fn rfc_base() {
        let sp = one(b"a,b,c\n1,\"x,y\",\"q\"\"q\"\n,\"\",z", STD);
        assert_eq!(
            rows(&sp),
            exp(&[
                &[("a", false), ("b", false), ("c", false)],
                &[("1", false), ("\"x,y\"", true), ("\"q\"\"q\"", true)],
                &[("", false), ("\"\"", true), ("z", false)],
            ])
        );
        assert_eq!(starts(&sp), [1, 2, 3]);
        assert_eq!(sp.finish, Ok(()));
        assert_eq!(sp.line, 3);
        assert_eq!(uq("\"x,y\"", &STD), "x,y");
        assert_eq!(uq("\"q\"\"q\"", &STD), "q\"q");
        assert_eq!(uq("\"\"", &STD), "");
        assert_eq!(uq("\"a\"\"b\"", &STD), "a\"b");
    }

    // --- PG farkları ---

    #[test]
    fn quote_opens_mid_field() {
        let sp = one(b"ab\"c,d\"e,f\n", STD);
        assert_eq!(rows(&sp), exp(&[&[("ab\"c,d\"e", true), ("f", false)]]));
        assert_eq!(uq("ab\"c,d\"e", &STD), "abc,de");
    }

    #[test]
    fn escape_differs_from_quote() {
        let sp = one(concat!(r#""a\"b","a\\b","a\b","a\",b""#, "\n").as_bytes(), BS);
        let got = rows(&sp);
        assert_eq!(
            got,
            exp(&[&[(r#""a\"b""#, true), (r#""a\\b""#, true), (r#""a\b""#, true), (r#""a\",b""#, true)]])
        );
        let vals: Vec<String> = got[0].iter().map(|(r, _)| uq(r, &BS)).collect();
        assert_eq!(vals, [r#"a"b"#, r"a\b", r"a\b", r#"a",b"#]);
        // Tırnak dışında kaçış düz veridir: ayırıcıyı kaçırmaz, çözülmez.
        let sp = one(concat!(r#"a\,b\\,"c""#, "\n").as_bytes(), BS);
        assert_eq!(rows(&sp), exp(&[&[(r"a\", false), (r"b\\", false), ("\"c\"", true)]]));
        assert_eq!(uq(r"b\\", &BS), r"b\\");
    }

    #[test]
    fn single_quote_and_backslash_delimiter() {
        let sp = one(b"'a\\b'\\c\\'it''s'\n", SQ);
        assert_eq!(rows(&sp), exp(&[&[("'a\\b'", true), ("c", false), ("'it''s'", true)]]));
        assert_eq!(uq("'a\\b'", &SQ), "a\\b");
        assert_eq!(uq("'it''s'", &SQ), "it's");
    }

    #[test]
    fn tab_delimiter() {
        let sp = one(b"a\tb\t\"c\td\"\n", TAB);
        assert_eq!(rows(&sp), exp(&[&[("a", false), ("b", false), ("\"c\td\"", true)]]));
    }

    // --- Satır sonları ---

    #[test]
    fn line_endings_end_records() {
        let sp = one(b"a\nb\r\nc\rd", STD);
        assert_eq!(rows(&sp), exp(&[&[("a", false)], &[("b", false)], &[("c", false)], &[("d", false)]]));
        assert_eq!(starts(&sp), [1, 2, 3, 4]);
        assert_eq!(sp.line, 4);
        // Karışık satır sonları: her kayıt `\n` ile gönderilir.
        assert_eq!(proj(b"a,1\nb,2\r\nc,3\rd,4", STD, &[true, true]), b"a,1\nb,2\nc,3\nd,4\n");
    }

    #[test]
    fn quoted_newlines_are_data_and_counted() {
        let sp = one(b"\"x\ny\",1\n\"p\r\nq\rr\",2\nz,3", STD);
        assert_eq!(
            rows(&sp),
            exp(&[
                &[("\"x\ny\"", true), ("1", false)],
                &[("\"p\r\nq\rr\"", true), ("2", false)],
                &[("z", false), ("3", false)],
            ])
        );
        assert_eq!(starts(&sp), [1, 3, 6]);
        assert_eq!(sp.line, 6);
    }

    #[test]
    fn cr_at_chunk_end_swallows_next_lf() {
        let sp = split(b"a\r\nb\n", STD, &[2]);
        assert_eq!(rows(&sp), exp(&[&[("a", false)], &[("b", false)]]));
        assert_eq!(starts(&sp), [1, 2]);
        assert_eq!(sp, one(b"a\r\nb\n", STD));
    }

    // --- RecordRules ---

    #[test]
    fn k_from_header_and_blank_skip() {
        let j = judge(b"a,b\n1,2\n\n3,4\n", true, None);
        assert_eq!(j.out, [RecordVerdict::Header, data(1), RecordVerdict::Skip, data(2)]);
        assert_eq!((j.rules.k(), j.rules.sent(), j.rules.empty_skipped()), (Some(2), 2, 1));
    }

    #[test]
    fn k_from_first_record_and_shape() {
        let j = judge(b"1,2,3\n\n4,5\n", false, None);
        assert_eq!(j.out, [data(1), RecordVerdict::Skip, RecordVerdict::Shape { record: 2, expected: 3, found: 2 }]);
    }

    #[test]
    fn blank_first_record_sets_k1() {
        let j = judge(b"\n1\n\n2,3\n", false, None);
        assert_eq!(j.out, [data(1), data(2), data(3), RecordVerdict::Shape { record: 4, expected: 1, found: 2 }]);
        assert_eq!(j.rules.k(), Some(1));
        let j = judge(b"\nx\n", true, None);
        assert_eq!(j.out, [RecordVerdict::Header, data(1)]);
        assert_eq!(j.rules.k(), Some(1));
        // K = 1 iken boş satır veridir (tek boş tırnaksız alan).
        let j = judge(b"a\n\nb\n", false, None);
        assert_eq!(j.out, [data(1), data(2), data(3)]);
        assert_eq!(j.rules.empty_skipped(), 0);
    }

    #[test]
    fn record_numbers_skip_header_and_blank_lines() {
        let j = judge(b"h1,h2\n\n\n1,2\n\n2,3,4\n", true, None);
        assert_eq!(
            j.out,
            [
                RecordVerdict::Header,
                RecordVerdict::Skip,
                RecordVerdict::Skip,
                data(1),
                RecordVerdict::Skip,
                RecordVerdict::Shape { record: 2, expected: 2, found: 3 }
            ]
        );
    }

    #[test]
    fn k_hint_checks_first_record() {
        let j = judge(b"1,2\n", false, Some(3));
        assert_eq!(j.out, [RecordVerdict::Shape { record: 1, expected: 3, found: 2 }]);
        let j = judge(b"a,b\n1,2,3\n", true, Some(3));
        assert_eq!(j.out[0], RecordVerdict::Shape { record: 0, expected: 3, found: 2 });
        let j = judge(b"a,b,c\n1,2,3\n", true, Some(3));
        assert_eq!(j.out, [RecordVerdict::Header, data(1)]);
    }

    #[test]
    fn shape_messages() {
        let f = ShapeFailure { record: 2, line: 5, kind: ShapeKind::Fields { expected: 2, found: 3 } };
        assert_eq!(f.message(), "Kayıt 2 (satır 5): 2 alan bekleniyordu, 3 bulundu.");
        let (_, p) = project(b"a\n\"b\nc", STD, false, &[true], &[]);
        let err = p.error().unwrap();
        assert_eq!(err, ShapeFailure { record: 2, line: 2, kind: ShapeKind::Unterminated });
        assert_eq!(err.message(), "Kayıt 2 (satır 2'de başlayan) kapanmamış tırnakla bitiyor.");
        // Projector alan uyuşmazlığını da `error`'a yazar; kayıt numarası başlığı saymaz.
        let (_, p) = project(b"h,i\n1,2\n\n3\n", STD, true, &[true, true], &[]);
        assert_eq!(p.error(), Some(ShapeFailure { record: 2, line: 4, kind: ShapeKind::Fields { expected: 2, found: 1 } }));
        assert_eq!(p.records(), 1);
        assert_eq!(p.empty_skipped(), 1);
    }

    #[test]
    fn unterminated_quote_at_eof() {
        assert_eq!(one(b"a\n\"b\nc", STD).finish, Err(Unterminated { start_line: 2 }));
        assert_eq!(one(b"\"a\\", BS).finish, Err(Unterminated { start_line: 1 }));
        assert_eq!(one(b"x,\"a\\\"", BS).finish, Err(Unterminated { start_line: 1 }));
        // `e = q` iken sondaki tırnak kapanıştır.
        let sp = one(b"\"a\"", STD);
        assert_eq!(sp.finish, Ok(()));
        assert_eq!(rows(&sp), exp(&[&[("\"a\"", true)]]));
    }

    // --- BOM ---

    #[test]
    fn bom_only_at_file_start_and_utf8() {
        let head = b"\xEF\xBB\xBFa,b\n";
        assert_eq!(strip_bom(head, CsvEncoding::Utf8), (true, 3));
        assert_eq!(strip_bom(head, CsvEncoding::Win1254), (true, 0));
        assert_eq!(strip_bom(b"a,b\n", CsvEncoding::Utf8), (false, 0));
        assert_eq!(strip_bom(b"\xEF\xBB", CsvEncoding::Utf8), (false, 0));
        // İkinci parça başındaki `EF BB BF` veridir: BOM yalnız ilk parçada denetlenir.
        let first: &[u8] = b"\xEF\xBB\xBFa\n";
        let second: &[u8] = b"\xEF\xBB\xBFb\n";
        let (_, skip) = strip_bom(first, CsvEncoding::Utf8);
        let mut s = Splitter::new(STD);
        let mut c = Collect::default();
        s.feed(&first[skip..], &mut c);
        s.feed(second, &mut c);
        s.finish(&mut c).unwrap();
        assert_eq!(c.recs[0].fields[0].0, b"a");
        assert_eq!(c.recs[1].fields[0].0, b"\xEF\xBB\xBFb");
    }

    #[test]
    fn dialect_from_format() {
        assert_eq!(Dialect::from_format(&CsvFormat::default()), STD);
        let f = CsvFormat { escape: "\\".into(), ..CsvFormat::default() };
        assert_eq!(Dialect::from_format(&f), BS);
        let f = CsvFormat { delimiter: "\t".into(), escape: String::new(), ..CsvFormat::default() };
        assert_eq!(Dialect::from_format(&f), TAB);
    }

    // --- Parça sınırı özellik testi ---

    const HARD_STD: &[u8] = b"id,ad,not\r\n1,\"\xC3\xA7ok\nsat\xC4\xB1rl\xC4\xB1\r\nalan\",\"a\"\"b\"\n\n2,x,\\.\r3,\"\\.\",y\r\n\r\n4,\"son\"\"\",\"\"\n5,ab\"c,d\"e,z";
    const HARD_BS: &[u8] = b"a,b\n\"x\\\"y\\\\\",\"p\r\nq\"\r\n\n\\.,\"\\.\"\r\"t\\x\",\"\"\n\"u\\\\\"\"\",v";
    const HARD_DOT: &[u8] = b"\\.\n\\.x\n\"\\.\"\n\n\\.\r\n\\.\ra\\.\n\\\n\\.";

    fn cases() -> Vec<(Vec<u8>, Dialect)> {
        let raw: &[(&[u8], Dialect)] = &[
            (b"a,b,c\n1,\"x,y\",\"q\"\"q\"\n,\"\",z", STD),
            (b"ab\"c,d\"e,f\n", STD),
            (concat!(r#""a\"b","a\\b","a\b","a\",b""#, "\n").as_bytes(), BS),
            (concat!(r#"a\,b\\,"c""#, "\n").as_bytes(), BS),
            (b"'a\\b'\\c\\'it''s'\n", SQ),
            (b"a\tb\t\"c\td\"\n", TAB),
            (b"a\nb\r\nc\rd", STD),
            (b"a,1\nb,2\r\nc,3\rd,4", STD),
            (b"\"x\ny\",1\n\"p\r\nq\rr\",2\nz,3", STD),
            (b"a\r\nb\n", STD),
            (b"a,b\n1,2\n\n3,4\n", STD),
            (b"\n1\n\n2,3\n", STD),
            (b"a\n\"b\nc", STD),
            (b"\"a\\", BS),
            (b"\"a\"", STD),
            (b"\xEF\xBB\xBFb\n", STD),
            (HARD_STD, STD),
            (HARD_BS, BS),
        ];
        let mut v: Vec<(Vec<u8>, Dialect)> = raw
            .iter()
            .map(|(b, d)| (b.to_vec(), *d))
        .collect();
        for d in [STD, BS, DOTE] {
            v.push((HARD_DOT.to_vec(), d));
        }
        v
    }

    #[test]
    fn every_split_point_matches_single_feed() {
        for (input, d) in cases() {
            let base = one(&input, d);
            let ctx = String::from_utf8_lossy(&input).into_owned();
            for cut in 0..=input.len() {
                assert_eq!(split(&input, d, &[cut]), base, "kesim {cut}: {ctx:?}");
            }
            let bytewise: Vec<usize> = (1..input.len()).collect();
            assert_eq!(split(&input, d, &bytewise), base, "1 bayt: {ctx:?}");

            // İzdüşüm de (her parçadan sonra `take_out` ile) aynı çıkışı, hatayı ve kayıt sayısını verir.
            let k = base.recs.first().map_or(1, |r| r.fields.len());
            let mut selections = vec![vec![true; k]];
            if k > 1 {
                let mut last_only = vec![false; k];
                last_only[k - 1] = true;
                selections.push(last_only);
            }
            for sel in &selections {
                for header in [false, true] {
                    let (out, p) = project(&input, d, header, sel, &[]);
                    let want = (out, p.error(), p.records());
                    for cut in 0..=input.len() {
                        let (out, p) = project(&input, d, header, sel, &[cut]);
                        assert_eq!((out, p.error(), p.records()), want, "izdüşüm kesim {cut}: {ctx:?}");
                    }
                    let (out, p) = project(&input, d, header, sel, &bytewise);
                    assert_eq!((out, p.error(), p.records()), want, "izdüşüm 1 bayt: {ctx:?}");
                }
            }
        }
    }

    #[test]
    fn hard_fixture_shape() {
        let sp = one(HARD_STD, STD);
        assert_eq!(sp.finish, Ok(()));
        assert_eq!(starts(&sp), [1, 2, 5, 6, 7, 8, 9, 10]);
        assert!(sp.recs[2].empty && sp.recs[5].empty);
        assert_eq!(sp.line, 10);
        assert_eq!(sp.recs[7].fields[1], (b"ab\"c,d\"e".to_vec(), true));
    }

    // --- İzdüşüm ---

    #[test]
    fn projection_keeps_raw_bytes() {
        let input = b"a,\"b,c\",d\r\n\"x\"\"y\",\\.,\"m\nn\"\r\n\n1,,3";
        let out = proj(input, STD, &[true, true, true]);
        assert_eq!(out, b"a,\"b,c\",d\n\"x\"\"y\",\\.,\"m\nn\"\n1,,3\n");
        // Tüm alanlar seçiliyken çıkış, ham alanların `d` ile birleşimidir.
        let sp = one(input, STD);
        let mut want = Vec::new();
        for r in sp.recs.iter().filter(|r| !r.empty) {
            let f: Vec<&[u8]> = r.fields.iter().map(|(b, _)| b.as_slice()).collect();
            want.extend(f.join(&b','));
            want.push(b'\n');
        }
        assert_eq!(out, want);
        let bs = proj(concat!(r#""a\"b",c\\d"#, "\n").as_bytes(), BS, &[true, true]);
        assert_eq!(bs, concat!(r#""a\"b",c\\d"#, "\n").as_bytes());
    }

    #[test]
    fn projection_subset_header_and_blank() {
        assert_eq!(proj(b"a,b,c\n1,,3\n\n", STD, &[false, true, true]), b"b,c\n,3\n");
        let (out, p) = project(b"h1,h2\n1,2\n\n3,4", STD, true, &[true, true], &[]);
        assert_eq!(out, b"1,2\n3,4\n");
        assert_eq!((p.records(), p.empty_skipped(), p.error()), (2, 1, None));
        // Fazla alanlar yazılmaz; kayıt sonunda `csv_shape`.
        let (out, p) = project(b"1,2,3\n", STD, false, &[true, true], &[]);
        assert_eq!(out, b"1,2");
        assert_eq!(p.error(), Some(ShapeFailure { record: 1, line: 1, kind: ShapeKind::Fields { expected: 2, found: 3 } }));
        assert_eq!(p.records(), 0);
    }

    // --- `\.` koruması ---

    #[test]
    fn dot_guard() {
        assert_eq!(proj(b"\\.\n", STD, &[true]), b"\"\\.\"\n");
        assert_eq!(proj(b"\\.", STD, &[true]), b"\"\\.\"\n");
        assert_eq!(proj(b"\\.\r\n\\.\r", STD, &[true]), b"\"\\.\"\n\"\\.\"\n");
        let dot = proj(b"\\.\n", DOTE, &[true]);
        assert_eq!(dot, b"\"\\..\"\n");
        assert_eq!(unquote(&dot[..dot.len() - 1], &DOTE), b"\\.");
        let bs = proj(b"\\.\n", BS, &[true]);
        assert_eq!(bs, b"\"\\\\.\"\n");
        assert_eq!(unquote(&bs[..bs.len() - 1], &BS), b"\\.");
        assert_eq!(quote_raw(b"\\.", &STD), b"\"\\.\"");
        assert_eq!(quote_raw(b"a\"b", &STD), b"\"a\"\"b\"");
        // Tırnaklı `"\."` olduğu gibi kalır; `\.x`, `a\.` ve tek `\` korunmaz.
        assert_eq!(proj(b"\"\\.\"\n", STD, &[true]), b"\"\\.\"\n");
        assert_eq!(proj(b"\\.x\na\\.\n\\\n\n", STD, &[true]), b"\\.x\na\\.\n\\\n\n");
        // K = 2: tek seçili alan korunur, iki seçili alan korunmaz.
        assert_eq!(proj(b"x,\\.\n", STD, &[false, true]), b"\"\\.\"\n");
        assert_eq!(proj(b"\\.,x\n", STD, &[true, true]), b"\\.,x\n");
        // `\.""`: `\.` sonrası tırnak açılır; alan tırnaklıdır ve koruma geri alınır (ham baytlar aynen gider).
        assert_eq!(proj(b"\\.\"\"\n", STD, &[true]), b"\\.\"\"\n");
        // Tırnak `\` iken: `\` tırnak açar; `\.\` tırnaklı alandır, önden yazılan koruma biçimi geri alınır.
        let qbs = Dialect { d: b',', q: b'\\', e: b'\\' };
        assert_eq!(quote_raw(b"\\.", &qbs), b"\\\\\\.\\");
        assert_eq!(proj(b"\\.\\,x\n", qbs, &[true, false]), b"\\.\\\n");
        // Parça sınırı `\` ile `.` arasında; ara `take_out` karar verilmemiş öneki göndermez.
        // (girdi, beklenen çıkış, lehçe, seçim)
        type Case<'a> = (&'a [u8], &'a [u8], Dialect, &'a [bool]);
        let cases: &[Case] = &[
            (b"\\.\n", b"\"\\.\"\n", STD, &[true]),
            (b"\\.x\n", b"\\.x\n", STD, &[true]),
            (b"\\\n", b"\\\n", STD, &[true]),
            (b"\\.\"\"\n", b"\\.\"\"\n", STD, &[true]),
            (b"\\.\\,x\n", b"\\.\\\n", qbs, &[true, false]),
        ];
        for &(input, want, d, sel) in cases {
            for cut in 0..=input.len() {
                let mut s = Splitter::new(d);
                let mut p = Projector::new(d, false, sel.to_vec());
                s.feed(&input[..cut], &mut p);
                let mut out = p.take_out();
                assert!(want.starts_with(&out), "{cut}");
                s.feed(&input[cut..], &mut p);
                out.extend(p.take_out());
                p.finish(&mut s);
                out.extend(p.take_out());
                assert_eq!(out, want, "{cut}");
            }
        }
    }

    /// Final inceleme I1: K ≥ 2 iken her gönderilen satır en az bir ayırıcı baytı içerir; ayırıcı `\` ya da `.`
    /// değilse satır tam `\.` olamaz. Doğrulayıcının kabul ettiği her ayırıcı, birkaç tırnak/kaçış ve `\`/`.`'tan
    /// kurulan tüm iki alanlı kayıtlar denenir. `\` ve `.` ayırıcıları (doğrulayıcı reddeder) bu satırı üretir.
    #[test]
    fn two_fields_never_send_end_marker_line() {
        let alphabet: [&[u8]; 6] = [b"", b"\\", b".", b"\\.", b".\\", b"x"];
        let quotes: [(&str, &str); 3] = [("\"", "\""), ("'", "\\"), ("~", "~")];
        let is_marker_line = |out: &[u8]| out.split(|b| *b == b'\n').any(|l| l == b"\\.");
        let mut checked = 0;
        for d in (0x20u8..=0x7E).chain(std::iter::once(b'\t')) {
            for (q, e) in quotes {
                let f = CsvFormat { delimiter: char::from(d).to_string(), quote: q.into(), escape: e.into(), ..CsvFormat::default() };
                let accepted = crate::validate::validate_format(&f).is_empty();
                if d == b'\\' || d == b'.' {
                    assert!(!accepted, "0x{d:02X}");
                }
                if !accepted {
                    continue;
                }
                let dia = Dialect::from_format(&f);
                for a in alphabet {
                    for b in alphabet {
                        let mut input = a.to_vec();
                        input.push(d);
                        input.extend_from_slice(b);
                        input.push(b'\n');
                        let (out, _) = project(&input, dia, false, &[true, true], &[]);
                        assert!(!is_marker_line(&out), "ayırıcı 0x{d:02X}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 1000, "{checked}");
        // Reddin gerekçesi: `\` ve `.` ayırıcıyla iki alanlı kayıt tam `\.` satırı olarak gönderilir.
        let bs = Dialect { d: b'\\', q: b'"', e: b'"' };
        assert_eq!(proj(b"\\.\n", bs, &[true, true]), b"\\.\n");
        let dot = Dialect { d: b'.', q: b'"', e: b'"' };
        assert_eq!(proj(b"\\.\n", dot, &[true, true]), b"\\.\n");
    }

    // --- Bellek sınırı (saf) ---

    /// Tam `IN_SLICE` boyunda, kayıt sınırında biten blok: her dilim aynı içerik ve durumla başlar.
    fn mixed_block() -> Vec<u8> {
        let recs: [&[u8]; 5] = [b"abc,def,ghi\n", b"\"x\ny\",2,\"z\"\"w\"\r\n", b"\n", b"p,q,r\r", b"\\.,\"\\.\",\\.\n"];
        let mut block = Vec::with_capacity(IN_SLICE);
        let mut i = 0;
        while block.len() + 32 <= IN_SLICE {
            block.extend_from_slice(recs[i % recs.len()]);
            i += 1;
        }
        let pad = IN_SLICE - block.len() - 5;
        block.extend(std::iter::repeat_n(b'x', pad));
        block.extend_from_slice(b",y,z\n");
        block
    }

    /// En kötü durum: her satır `\.` (K = 1, `e = \`: 3 girdi baytı → 6 çıkış baytı).
    fn dot_block() -> Vec<u8> {
        let mut block = b"\\.\n".repeat((IN_SLICE - 4) / 3);
        block.extend_from_slice(b"\\.\r\n");
        assert_eq!(block.len(), IN_SLICE);
        block
    }

    /// Karar 5 döngüsü: `READ_BUF` okuma, `IN_SLICE` dilimleri, `FLUSH_AT`'te gönderim. En büyük `out`'u döner.
    fn pump(stream: &[u8], d: Dialect, selected: &[bool]) -> (usize, u64, u64) {
        let mut s = Splitter::new(d);
        let mut p = Projector::new(d, false, selected.to_vec());
        let (mut max, mut sent) = (0, 0u64);
        for read in stream.chunks(READ_BUF) {
            for slice in read.chunks(IN_SLICE) {
                s.feed(slice, &mut p);
                assert!(p.out_len() <= OUT_MAX, "{}", p.out_len());
                max = max.max(p.out_len());
                if p.out_len() >= FLUSH_AT {
                    sent += p.take_out().len() as u64;
                }
            }
        }
        p.finish(&mut s);
        assert_eq!(p.error(), None);
        sent += p.take_out().len() as u64;
        (max, p.records(), sent)
    }

    #[test]
    fn memory_bound_independent_of_size() {
        let mixed = mixed_block();
        let mixed_recs = one(&mixed, STD).recs.iter().filter(|r| !r.empty).count() as u64;
        let dot = dot_block();
        // (önek, blok, lehçe, seçim, blok başına kayıt)
        type Config<'a> = (&'a [u8], &'a [u8], Dialect, &'a [bool], u64);
        let configs: [Config; 4] = [
            (b"", &mixed, STD, &[true, false, true], mixed_recs),
            (b"", &dot, BS, &[true], (IN_SLICE as u64 - 1) / 3),
            (b"\n", &dot, BS, &[true], (IN_SLICE as u64 - 1) / 3),
            (b"\n\n", &dot, DOTE, &[true], (IN_SLICE as u64 - 1) / 3),
        ];
        for (prefix, block, d, sel, per_block) in configs {
            let mut maxes = Vec::new();
            for mib in [8usize, 64] {
                let blocks = mib * 1024 * 1024 / IN_SLICE;
                let mut stream = prefix.to_vec();
                stream.extend(block.repeat(blocks));
                let (max, records, sent) = pump(&stream, d, sel);
                assert_eq!(records, per_block * blocks as u64 + prefix.len() as u64);
                assert!(sent > 0);
                maxes.push(max);
            }
            assert!(maxes[0] <= OUT_MAX && maxes[0] >= FLUSH_AT, "{maxes:?}");
            assert_eq!(maxes[0], maxes[1], "en büyük out dosya boyutundan bağımsız olmalı");
        }
    }

    // --- Counter ---

    fn count(input: &[u8], header: bool, target: Option<u64>) -> (Counter, Result<(), Unterminated>, u64) {
        let mut s = Splitter::new(STD);
        let mut c = Counter::new(STD, header, None, target);
        s.feed(input, &mut c);
        let res = c.finish(&mut s);
        (c, res, s.line())
    }

    #[test]
    fn counter_finds_nth_sent_record() {
        let input = b"h1,h2\n\n\"a\nb\",1\r\n\n2,\"x\r\ny\"\n3,z\n";
        let (c, res, line) = count(input, true, Some(3));
        assert_eq!(res, Ok(()));
        assert_eq!((c.records(), c.sent(), line), (6, 3, 9));
        assert_eq!(c.found(), Some(&FoundRecord { record: 3, line: 8, raw: b"3,z".to_vec(), truncated: false }));
        let (mut c, ..) = count(input, true, Some(2));
        let f = c.take_found().unwrap();
        assert_eq!((f.record, f.line, f.raw.as_slice()), (2, 6, &b"2,\"x\r\ny\""[..]));
        let (c, ..) = count(input, true, Some(1));
        assert_eq!(c.found().map(|f| (f.line, f.raw.clone())), Some((3, b"\"a\nb\",1".to_vec())));
        let (c, ..) = count(input, true, Some(9));
        assert_eq!(c.found(), None);
        // Sayım kipi: hedef yokken yalnız sayar.
        let (c, ..) = count(input, false, None);
        assert_eq!((c.records(), c.found()), (6, None));
    }

    #[test]
    fn counter_truncates_and_handles_unterminated() {
        let mut input = b"a\n".to_vec();
        input.extend(std::iter::repeat_n(b'b', 5000));
        input.extend_from_slice(b",c\n");
        let (c, ..) = count(&input, false, Some(2));
        let f = c.found().unwrap();
        assert_eq!((f.record, f.line, f.raw.len(), f.truncated), (2, 2, RAW_MAX, true));
        // Boş alanların ayırıcıları da toplanır.
        let (c, ..) = count(b",,x\n", false, Some(1));
        assert_eq!(c.found().unwrap().raw, b",,x");
        let (c, res, _) = count(b"a\n\"bc\nd", false, Some(2));
        assert_eq!(res, Err(Unterminated { start_line: 2 }));
        assert_eq!(c.found(), Some(&FoundRecord { record: 2, line: 2, raw: b"\"bc\nd".to_vec(), truncated: false }));
    }

    /// `k_hint` ile sayım izdüşümle aynı numaralandırır: K = 2 iken ilk boş satır atlanır (ipucusuz K = 1 olurdu).
    #[test]
    fn counter_k_hint_matches_projector() {
        let input = b"\n1,2\n3,x\n";
        let (_, p) = project(input, STD, false, &[true, true], &[]);
        assert_eq!((p.records(), p.empty_skipped()), (2, 1));
        let find = |k_hint, target| {
            let mut s = Splitter::new(STD);
            let mut c = Counter::new(STD, false, k_hint, Some(target));
            s.feed(input, &mut c);
            c.finish(&mut s).unwrap();
            c.take_found().map(|f| (f.line, f.raw))
        };
        assert_eq!(find(Some(2), 2), Some((3, b"3,x".to_vec())));
        assert_eq!(find(Some(2), 1), Some((2, b"1,2".to_vec())));
        // İpucusuz: boş satır K = 1 kurar ve 1. kayıt olur; numaralar kayar.
        assert_eq!(find(None, 2), Some((2, b"1,2".to_vec())));
        // Başlık K'ye uymazsa başlık 0. kayıt olarak bulunur (izdüşümde `Shape { record: 0 }`).
        let mut s = Splitter::new(STD);
        let mut c = Counter::new(STD, true, Some(3), Some(0));
        s.feed(b"a,b\n1,2,3\n", &mut c);
        c.finish(&mut s).unwrap();
        assert_eq!(c.found().map(|f| f.raw.as_slice()), Some(&b"a,b"[..]));
    }
}
