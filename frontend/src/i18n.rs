//! Translations: Uzbek (Latin), Uzbek (Cyrillic) and Russian.

const STORAGE_KEY: &str = "suhbat.lang";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    UzLatn,
    UzCyrl,
    Ru,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::UzLatn, Lang::UzCyrl, Lang::Ru];

    /// Short label for the language switcher.
    pub fn short(self) -> &'static str {
        match self {
            Lang::UzLatn => "UZ",
            Lang::UzCyrl => "ЎЗ",
            Lang::Ru => "RU",
        }
    }

    /// Full name, used for screen readers.
    pub fn name(self) -> &'static str {
        match self {
            Lang::UzLatn => "O‘zbekcha (lotin)",
            Lang::UzCyrl => "Ўзбекча (кирилл)",
            Lang::Ru => "Русский",
        }
    }

    /// BCP 47 code, used for <html lang> and storage.
    pub fn code(self) -> &'static str {
        match self {
            Lang::UzLatn => "uz-Latn",
            Lang::UzCyrl => "uz-Cyrl",
            Lang::Ru => "ru",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    /// Language saved from the last visit, or Uzbek (Latin) by default.
    pub fn load() -> Lang {
        storage()
            .and_then(|s| s.get_item(STORAGE_KEY).ok().flatten())
            .and_then(|c| Lang::from_code(&c))
            .unwrap_or(Lang::UzLatn)
    }

    /// Remembers the choice and updates <html lang> for screen readers.
    pub fn apply(self) {
        if let Some(s) = storage() {
            let _ = s.set_item(STORAGE_KEY, self.code());
        }
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = el.set_attribute("lang", self.code());
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub struct Texts {
    pub tagline: &'static str,
    pub phone_title: &'static str,
    pub phone_hint: &'static str,
    pub phone_label: &'static str,
    pub continue_: &'static str,
    pub invalid_phone: &'static str,
    pub code_title: &'static str,
    pub code_sent_to: &'static str,
    pub code_label: &'static str,
    pub verify: &'static str,
    pub wrong_code: &'static str,
    pub resend_wait: fn(u32) -> String,
    pub resend: &'static str,
    pub change_number: &'static str,
    pub demo_hint: fn(&str) -> String,
    pub network_error: &'static str,
    pub too_many_requests: &'static str,
    pub too_many_attempts: &'static str,
    pub code_expired: &'static str,
    pub name_title: &'static str,
    pub name_hint: &'static str,
    pub name_label: &'static str,
    pub invalid_name: &'static str,
    pub save: &'static str,
    pub new_chat: &'static str,
    pub new_chat_hint: &'static str,
    pub start: &'static str,
    pub cancel: &'static str,
    pub user_not_found: &'static str,
    pub own_number: &'static str,
    pub no_chats: &'static str,
    pub connecting: &'static str,
    pub loading: &'static str,
    pub no_messages: &'static str,
    pub delete_chat: &'static str,
    pub delete: &'static str,
    pub delete_confirm: fn(&str) -> String,
    pub delete_for_both: fn(&str) -> String,
    pub search: &'static str,
    pub no_results: &'static str,
    pub you: &'static str,
    pub online: &'static str,
    pub last_seen: &'static str,
    pub typing: &'static str,
    pub select_chat: &'static str,
    pub select_chat_hint: &'static str,
    pub message_placeholder: &'static str,
    pub send: &'static str,
    pub back: &'static str,
    pub sent: &'static str,
    pub read: &'static str,
    pub logout: &'static str,
    pub language: &'static str,
}

static UZ_LATN: Texts = Texts {
    tagline: "Tez, xavfsiz va qulay muloqot",
    phone_title: "Telefon raqamingiz",
    phone_hint: "Raqamingizni kiriting — biz sizga SMS orqali tasdiqlash kodini yuboramiz.",
    phone_label: "Telefon raqami",
    continue_: "Davom etish",
    invalid_phone: "Noto‘g‘ri raqam. Masalan: 90 123 45 67",
    code_title: "Tasdiqlash kodi",
    code_sent_to: "Kod quyidagi raqamga yuborildi:",
    code_label: "6 xonali kod",
    verify: "Tasdiqlash",
    wrong_code: "Kod noto‘g‘ri. Qaytadan urinib ko‘ring.",
    resend_wait: |n| format!("Kodni {n} soniyadan so‘ng qayta yuborish mumkin"),
    resend: "Kodni qayta yuborish",
    change_number: "Raqamni o‘zgartirish",
    demo_hint: |code| format!("Demo rejim: kod — {code}"),
    network_error: "Server bilan aloqa yo‘q. Internetni tekshiring.",
    too_many_requests: "Juda ko‘p urinish. Birozdan so‘ng qayta urinib ko‘ring.",
    too_many_attempts: "Ko‘p marta noto‘g‘ri kiritildi. Yangi kod so‘rang.",
    code_expired: "Kod eskirgan. Yangi kod so‘rang.",
    name_title: "Ismingiz",
    name_hint: "Suhbatdoshlaringiz sizni shu ism bilan ko‘radi.",
    name_label: "Ism va familiya",
    invalid_name: "Ismni kiriting (64 belgigacha).",
    save: "Saqlash",
    new_chat: "Yangi suhbat",
    new_chat_hint: "Suhbatdoshingizning telefon raqamini kiriting.",
    start: "Boshlash",
    cancel: "Bekor qilish",
    user_not_found: "Bu raqam Suhbatda ro‘yxatdan o‘tmagan.",
    own_number: "Bu sizning raqamingiz.",
    no_chats: "Hali suhbatlar yo‘q. «+» tugmasini bosib, yangi suhbat boshlang.",
    connecting: "Ulanmoqda…",
    loading: "Yuklanmoqda…",
    no_messages: "Hali xabarlar yo‘q. Birinchi bo‘lib yozing!",
    delete_chat: "Suhbatni o‘chirish",
    delete: "O‘chirish",
    delete_confirm: |name| format!("{name} bilan suhbat va barcha xabarlar o‘chirilsinmi?"),
    delete_for_both: |name| format!("{name} uchun ham o‘chirish"),
    search: "Qidirish",
    no_results: "Hech narsa topilmadi",
    you: "Siz",
    online: "onlayn",
    last_seen: "yaqinda faol edi",
    typing: "yozmoqda…",
    select_chat: "Suhbatni tanlang",
    select_chat_hint: "Ro‘yxatdan suhbatni tanlang va xabar yozishni boshlang.",
    message_placeholder: "Xabar yozing…",
    send: "Yuborish",
    back: "Orqaga",
    sent: "Yuborildi",
    read: "O‘qildi",
    logout: "Chiqish",
    language: "Til",
};

static UZ_CYRL: Texts = Texts {
    tagline: "Тез, хавфсиз ва қулай мулоқот",
    phone_title: "Телефон рақамингиз",
    phone_hint: "Рақамингизни киритинг — биз сизга SMS орқали тасдиқлаш кодини юборамиз.",
    phone_label: "Телефон рақами",
    continue_: "Давом этиш",
    invalid_phone: "Нотўғри рақам. Масалан: 90 123 45 67",
    code_title: "Тасдиқлаш коди",
    code_sent_to: "Код қуйидаги рақамга юборилди:",
    code_label: "6 хонали код",
    verify: "Тасдиқлаш",
    wrong_code: "Код нотўғри. Қайтадан уриниб кўринг.",
    resend_wait: |n| format!("Кодни {n} сониядан сўнг қайта юбориш мумкин"),
    resend: "Кодни қайта юбориш",
    change_number: "Рақамни ўзгартириш",
    demo_hint: |code| format!("Демо режим: код — {code}"),
    network_error: "Сервер билан алоқа йўқ. Интернетни текширинг.",
    too_many_requests: "Жуда кўп уриниш. Бироздан сўнг қайта уриниб кўринг.",
    too_many_attempts: "Кўп марта нотўғри киритилди. Янги код сўранг.",
    code_expired: "Код эскирган. Янги код сўранг.",
    name_title: "Исмингиз",
    name_hint: "Суҳбатдошларингиз сизни шу исм билан кўради.",
    name_label: "Исм ва фамилия",
    invalid_name: "Исмни киритинг (64 белгигача).",
    save: "Сақлаш",
    new_chat: "Янги суҳбат",
    new_chat_hint: "Суҳбатдошингизнинг телефон рақамини киритинг.",
    start: "Бошлаш",
    cancel: "Бекор қилиш",
    user_not_found: "Бу рақам Суҳбатда рўйхатдан ўтмаган.",
    own_number: "Бу сизнинг рақамингиз.",
    no_chats: "Ҳали суҳбатлар йўқ. «+» тугмасини босиб, янги суҳбат бошланг.",
    connecting: "Уланмоқда…",
    loading: "Юкланмоқда…",
    no_messages: "Ҳали хабарлар йўқ. Биринчи бўлиб ёзинг!",
    delete_chat: "Суҳбатни ўчириш",
    delete: "Ўчириш",
    delete_confirm: |name| format!("{name} билан суҳбат ва барча хабарлар ўчирилсинми?"),
    delete_for_both: |name| format!("{name} учун ҳам ўчириш"),
    search: "Қидириш",
    no_results: "Ҳеч нарса топилмади",
    you: "Сиз",
    online: "онлайн",
    last_seen: "яқинда фаол эди",
    typing: "ёзмоқда…",
    select_chat: "Суҳбатни танланг",
    select_chat_hint: "Рўйхатдан суҳбатни танланг ва хабар ёзишни бошланг.",
    message_placeholder: "Хабар ёзинг…",
    send: "Юбориш",
    back: "Орқага",
    sent: "Юборилди",
    read: "Ўқилди",
    logout: "Чиқиш",
    language: "Тил",
};

static RU: Texts = Texts {
    tagline: "Быстрое, безопасное и удобное общение",
    phone_title: "Ваш номер телефона",
    phone_hint: "Введите номер — мы отправим вам код подтверждения по SMS.",
    phone_label: "Номер телефона",
    continue_: "Продолжить",
    invalid_phone: "Неверный номер. Например: 90 123 45 67",
    code_title: "Код подтверждения",
    code_sent_to: "Код отправлен на номер:",
    code_label: "6-значный код",
    verify: "Подтвердить",
    wrong_code: "Неверный код. Попробуйте ещё раз.",
    resend_wait: |n| format!("Отправить код повторно через {n} сек."),
    resend: "Отправить код повторно",
    change_number: "Изменить номер",
    demo_hint: |code| format!("Демо-режим: код — {code}"),
    network_error: "Нет связи с сервером. Проверьте интернет.",
    too_many_requests: "Слишком много попыток. Попробуйте чуть позже.",
    too_many_attempts: "Слишком много неверных попыток. Запросите новый код.",
    code_expired: "Срок действия кода истёк. Запросите новый.",
    name_title: "Ваше имя",
    name_hint: "Так вас будут видеть собеседники.",
    name_label: "Имя и фамилия",
    invalid_name: "Введите имя (до 64 символов).",
    save: "Сохранить",
    new_chat: "Новый чат",
    new_chat_hint: "Введите номер телефона собеседника.",
    start: "Начать",
    cancel: "Отмена",
    user_not_found: "Этот номер не зарегистрирован в Suhbat.",
    own_number: "Это ваш номер.",
    no_chats: "Чатов пока нет. Нажмите «+», чтобы начать новый.",
    connecting: "Подключение…",
    loading: "Загрузка…",
    no_messages: "Сообщений пока нет. Напишите первым!",
    delete_chat: "Удалить чат",
    delete: "Удалить",
    delete_confirm: |name| format!("Удалить чат с {name} и все сообщения?"),
    delete_for_both: |name| format!("Также удалить для {name}"),
    search: "Поиск",
    no_results: "Ничего не найдено",
    you: "Вы",
    online: "в сети",
    last_seen: "был(а) недавно",
    typing: "печатает…",
    select_chat: "Выберите чат",
    select_chat_hint: "Выберите чат из списка и начните переписку.",
    message_placeholder: "Сообщение…",
    send: "Отправить",
    back: "Назад",
    sent: "Отправлено",
    read: "Прочитано",
    logout: "Выйти",
    language: "Язык",
};

pub fn tr(lang: Lang) -> &'static Texts {
    match lang {
        Lang::UzLatn => &UZ_LATN,
        Lang::UzCyrl => &UZ_CYRL,
        Lang::Ru => &RU,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_round_trip() {
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), Some(l));
        }
        assert_eq!(Lang::from_code("en"), None);
    }

    #[test]
    fn countdown_text_contains_seconds() {
        for l in Lang::ALL {
            assert!((tr(l).resend_wait)(42).contains("42"));
            assert!((tr(l).demo_hint)("654321").contains("654321"));
            assert!((tr(l).delete_confirm)("Aziz").contains("Aziz"));
            assert!((tr(l).delete_for_both)("Aziz").contains("Aziz"));
        }
    }
}
