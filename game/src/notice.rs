//! Окна о важном: что случилось и кнопка. Всё то же есть и в журнале.

use world::{CityNews, Gossip, News, ShipId, Time, View};

use crate::journal;
use crate::menu::Page;

/// От настроения зависят цвет и кнопка.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Bad,
    Good,
    /// И хорошее, и плохое сразу.
    Mixed,
    /// Ждут ответа.
    Question,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: &'static str,
    /// Куда ведёт. `None` – просто закрыть окно.
    pub page: Option<Page>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub mood: Mood,
    /// От кого и что.
    pub lines: Vec<(String, String)>,
    /// Сколько ещё событий не поместилось.
    pub more: usize,
    pub buttons: Vec<Button>,
    pub selected: usize,
}

/// Столько событий помещается в одно окно.
const LINES: usize = 4;

impl Notice {
    fn new(mood: Mood, line: (String, String), page: Option<(&'static str, Page)>) -> Notice {
        let mut buttons = vec![Button { label: close_label(mood), page: None }];
        if let Some((label, page)) = page {
            // Вопрос задают затем, чтобы на него ответили.
            let place = if mood == Mood::Question { 0 } else { 1 };
            buttons.insert(place, Button { label, page: Some(page) });
        }
        Notice { mood, lines: vec![line], more: 0, buttons, selected: 0 }
    }

    /// Отказ: команду не приняли.
    pub fn refusal(text: &str) -> Notice {
        Notice::new(Mood::Bad, (String::new(), text.into()), None)
    }

    /// Окно для этой новости, если она того стоит.
    pub fn of(view: &View, time: Time, news: &News) -> Option<Notice> {
        let ship = |id: &ShipId| view.ship(*id).map(|_| ("К кораблю", Page::Ship(*id)));
        let (mood, page) = match news {
            News::Broken { ship: id, .. }
            | News::Failed { ship: id, .. }
            | News::BatteryDead { ship: id }
            | News::Exhausted { ship: id, .. }
            | News::Robbed { ship: id, .. } => (Mood::Bad, ship(id)),
            News::Stolen { .. } | News::Plundered { .. } => (Mood::Bad, None),
            News::OxygenLow { .. } => (Mood::Bad, Some(("К модулю", Page::Module))),
            News::Introduced { ship: id } => (Mood::Good, ship(id)),
            News::City(CityNews::Promo(_)) => (Mood::Good, Some(("Цены", Page::Ceres))),
            News::RaidFled
            | News::AmbushRepelled { .. }
            | News::AmbushEscaped { .. }
            | News::Captured { .. }
            | News::HelpCame => (Mood::Good, None),
            News::Neighbour { who, what } => match what {
                Gossip::Asks(_) => (Mood::Question, Some(("Помочь", Page::Neighbour(*who)))),
                Gossip::Reminds { .. } => (Mood::Bad, Some(("К соседу", Page::Neighbour(*who)))),
                Gossip::Died { .. } => (Mood::Bad, None),
                Gossip::Brought { .. } | Gossip::Repaid { .. } | Gossip::Thanks { .. } => (Mood::Good, None),
                _ => return None,
            },
            _ => return None,
        };
        let (source, text, _) = journal::phrase(view, time, news);
        Some(Notice::new(mood, (source, text), page))
    }

    pub fn title(&self) -> &'static str {
        match self.mood {
            Mood::Bad => "Неприятность",
            Mood::Good => "Хорошая новость",
            Mood::Mixed => "Новости",
            Mood::Question => "Вас просят",
        }
    }

    /// Добавляет к открытому окну ещё одно событие.
    pub fn join(&mut self, other: Notice) {
        let question = |one: &Notice| one.mood == Mood::Question;
        if question(&other) && !question(self) {
            // Вопрос важнее: на него ждут ответа.
            let before = std::mem::replace(self, other);
            self.lines.extend(before.lines);
            self.more += before.more;
        } else {
            if self.mood != other.mood && !question(self) {
                self.mood = Mood::Mixed;
            }
            self.lines.extend(other.lines);
            self.more += other.more;
            if !question(self) {
                // Событий несколько, и вести к одному кораблю уже незачем.
                self.buttons = vec![Button { label: close_label(self.mood), page: None }];
                self.selected = 0;
            }
        }
        let extra = self.lines.len().saturating_sub(LINES);
        self.lines.truncate(LINES);
        self.more += extra;
    }

    pub fn turn(&mut self, step: usize) {
        self.selected = (self.selected + step) % self.buttons.len();
    }
}

fn close_label(mood: Mood) -> &'static str {
    match mood {
        Mood::Bad => "Жаль",
        Mood::Good => "Ура",
        Mood::Mixed => "Ну и ладно",
        Mood::Question => "Потом",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use world::{Aid, Failure, Mass, ProspectorId, Request};

    fn notice(news: News) -> Notice {
        Notice::of(&Game::new(812).view(), 0, &news).unwrap()
    }

    fn failed() -> Notice {
        notice(News::Failed { ship: ShipId(1), why: Failure::NoFuel })
    }

    fn labels(notice: &Notice) -> Vec<&'static str> {
        notice.buttons.iter().map(|button| button.label).collect()
    }

    #[test]
    fn mood_gives_the_button() {
        assert_eq!(labels(&failed()), ["Жаль", "К кораблю"]);
        assert_eq!(labels(&notice(News::HelpCame)), ["Ура"]);
        let view = Game::new(812).view();
        assert_eq!(
            Notice::of(&view, 0, &News::Accepted { ship: ShipId(1) }),
            None,
            "мелочи окон не открывают"
        );
    }

    #[test]
    fn several_events_share_a_window() {
        let mut one = failed();
        one.join(notice(News::HelpCame));
        assert_eq!((one.mood, labels(&one)), (Mood::Mixed, vec!["Ну и ладно"]));
        for _ in 0..5 {
            one.join(failed());
        }
        assert_eq!((one.lines.len(), one.more), (LINES, 3));
    }

    #[test]
    fn question_is_never_lost_in_the_crowd() {
        let request = Request { aid: Aid::Water, mass: Mass::tons(2), until: 0 };
        let ask = || notice(News::Neighbour { who: ProspectorId(1), what: Gossip::Asks(request) });
        let (mut first, mut last) = (ask(), failed());
        first.join(failed());
        last.join(ask());
        for one in [first, last] {
            assert_eq!((one.mood, labels(&one)), (Mood::Question, vec!["Помочь", "Потом"]));
            assert!(one.lines[0].1.contains("2 т воды"));
        }
    }
}
