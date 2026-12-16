#include "menu.h"

#include <algorithm>

#include <windows.h>

#include "vmod/util.h"

namespace shop {

using vmod::PhoneButton;
using vmod::PhoneCard;
using vmod::PhoneTile;
using vmod::PhoneView;
using vmod::widen;

namespace {

// The two apps the mod adds to the shops' own.
constexpr vmod::Rgb kOwnedColor = 0x3B82F6;
constexpr vmod::Rgb kStatusColor = 0x64748B;

PhoneButton button(const std::string& label, bool primary, bool selected, bool dim = false) {
    PhoneButton b;
    b.label = widen(label);
    b.primary = primary;
    b.selected = selected;
    b.dim = dim;
    return b;
}

PhoneCard line(const std::string& title, const std::string& right, const std::string& subtitle = {}) {
    PhoneCard card;
    card.compact = true;
    card.title = widen(title);
    card.right = widen(right);
    card.subtitle = widen(subtitle);
    return card;
}

/// "car.example_compact" -> "example-compact": the end of a page's address.
std::string slug(const std::string& id) {
    std::string tail = id.substr(id.rfind('.') == std::string::npos ? 0 : id.rfind('.') + 1);
    for (char& c : tail) {
        if (c == '_' || c == ' ') c = '-';
    }
    return vmod::lower(tail);
}

}  // namespace

void Menu::toast(const std::string& message, bool bad) {
    toast_ = message;
    toast_bad_ = bad;
    toast_until_ = GetTickCount64() + 4500;
}

int Menu::home_count() const { return static_cast<int>(shop_.catalog().apps.size()) + 2; }

const Item* Menu::list_item(int row) const {
    const Catalog& catalog = shop_.catalog();
    if (row < 0) return nullptr;
    if (page_ == Page::App) {
        if (app_ >= catalog.apps.size()) return nullptr;
        const App& app = catalog.apps[app_];
        if (tab_ < 0 || static_cast<size_t>(tab_) >= app.categories.size()) return nullptr;
        const Category& category = app.categories[static_cast<size_t>(tab_)];
        if (static_cast<size_t>(row) >= category.items.size()) return nullptr;
        return &catalog.items[category.items[static_cast<size_t>(row)]];
    }
    if (page_ == Page::Owned) {
        const std::vector<Owned> owned = shop_.owned();
        if (static_cast<size_t>(row) >= owned.size()) return nullptr;
        return catalog.find(owned[static_cast<size_t>(row)].id);
    }
    return nullptr;
}

int Menu::list_count() const {
    const Catalog& catalog = shop_.catalog();
    switch (page_) {
        case Page::App: {
            if (app_ >= catalog.apps.size()) return 0;
            const App& app = catalog.apps[app_];
            if (tab_ < 0 || static_cast<size_t>(tab_) >= app.categories.size()) return 0;
            return static_cast<int>(app.categories[static_cast<size_t>(tab_)].items.size());
        }
        case Page::Owned: return static_cast<int>(shop_.owned().size());
        case Page::Status: return rows_;
        default: return 0;
    }
}

void Menu::handle(vmod::Nav nav) {
    using vmod::Nav;
    if (nav == Nav::Toggle) {
        open_ = !open_;
        left_by_back_ = false;
        sheet_ = false;
        if (open_) {
            page_ = Page::Home;  // a phone taken out again starts at its home screen
            home_ = 0;
            shop_.request_money();
            money_asked_ = GetTickCount64();
        }
        return;
    }
    if (!open_ || nav == Nav::None) return;
    if (nav == Nav::Select) {
        select();
        return;
    }
    if (nav == Nav::Back) {
        back();
        return;
    }

    if (page_ == Page::Home) {
        const int count = home_count();
        switch (nav) {
            case Nav::Left: home_ = (home_ + count - 1) % count; break;
            case Nav::Right: home_ = (home_ + 1) % count; break;
            case Nav::Up:
                if (home_ - columns_ >= 0) home_ -= columns_;
                break;
            case Nav::Down:
                if (home_ + columns_ < count) {
                    home_ += columns_;
                } else if (home_ / columns_ < (count - 1) / columns_) {
                    home_ = count - 1;  // the last row is shorter
                }
                break;
            default: break;
        }
        return;
    }

    if (page_ == Page::Detail) {
        if (sheet_) {
            sheet_button_ = 1 - sheet_button_;
            return;
        }
        const int count = std::max(1, buttons_);
        if (nav == Nav::Up) button_ = (button_ + count - 1) % count;
        if (nav == Nav::Down) button_ = (button_ + 1) % count;
        return;
    }

    const int rows = std::max(1, list_count());
    switch (nav) {
        case Nav::Up: row_ = (row_ + rows - 1) % rows; break;
        case Nav::Down: row_ = (row_ + 1) % rows; break;
        case Nav::Left:
        case Nav::Right: {
            if (page_ != Page::App || app_ >= shop_.catalog().apps.size()) break;
            const int tabs = static_cast<int>(shop_.catalog().apps[app_].categories.size());
            if (tabs < 2) break;
            tab_ = (tab_ + (nav == Nav::Right ? 1 : tabs - 1)) % tabs;
            row_ = 0;
            break;
        }
        default: break;
    }
}

void Menu::back() {
    switch (page_) {
        case Page::Home:
            open_ = false;
            left_by_back_ = true;
            break;
        case Page::Detail:
            if (sheet_) {
                sheet_ = false;
            } else {
                page_ = detail_from_;  // the list is where it was left
            }
            break;
        default: page_ = Page::Home; break;
    }
}

void Menu::select() {
    const Catalog& catalog = shop_.catalog();
    std::string error;
    switch (page_) {
        case Page::Home: {
            const int apps = static_cast<int>(catalog.apps.size());
            if (home_ < apps) {
                page_ = Page::App;
                app_ = static_cast<size_t>(home_);
                tab_ = 0;
            } else if (home_ == apps) {
                page_ = Page::Owned;
            } else {
                page_ = Page::Status;
            }
            row_ = 0;
            break;
        }
        case Page::App:
        case Page::Owned: {
            const Item* item = list_item(row_);
            if (!item) break;
            detail_from_ = page_;
            item_ = item->id;
            page_ = Page::Detail;
            button_ = 0;
            buttons_ = (!shop_.owns(item->id) || item->redeliver) ? 2 : 1;
            sheet_ = false;
            break;
        }
        case Page::Status: break;
        case Page::Detail: {
            const Item* item = catalog.find(item_);
            if (!item) {
                back();
                break;
            }
            if (sheet_) {
                if (sheet_button_ == 0 && !shop_.request_buy(item->id, &error)) toast(error, true);
                sheet_ = false;
                break;
            }
            const bool owned = shop_.owns(item->id);
            const bool has_action = !owned || item->redeliver;
            const int count = has_action ? 2 : 1;
            if (button_ >= count - 1) {  // "Back" is the last button
                back();
                break;
            }
            if (owned) {
                if (!shop_.request_deliver(item->id, &error)) toast(error, true);
                break;
            }
            const std::string why = shop_.blocked(*item, true);
            if (!why.empty()) {
                toast(why, true);
                break;
            }
            sheet_ = true;
            sheet_button_ = 1;  // "no" is where the cursor starts
            break;
        }
    }
}

void Menu::fill_home(PhoneView& v, const Status& status) {
    const Catalog& catalog = shop_.catalog();
    const Lang lang = shop_.language();
    v.screen = PhoneView::Screen::Home;
    v.title = widen(tr(lang, Text::Home));
    v.subtitle = widen(std::string(tr(lang, Text::Money)) + ": " +
                       (status.money_known ? format_money(status.money, catalog.currency)
                                           : std::string(tr(lang, Text::MoneyUnknown))));
    for (const App& app : catalog.apps) {
        PhoneTile tile;
        tile.label = widen(app.name);
        tile.icon = widen(app.icon);
        tile.glyph = widen(app.glyph);
        tile.color = app.color;
        v.tiles.push_back(std::move(tile));
    }
    PhoneTile mine;
    mine.label = widen(tr(lang, Text::MyItems));
    mine.glyph = L"key";
    mine.color = kOwnedColor;
    const size_t owned = shop_.owned().size();
    if (owned > 0) mine.badge = std::to_wstring(owned);
    v.tiles.push_back(std::move(mine));
    PhoneTile state;
    state.label = widen(tr(lang, Text::ModStatus));
    state.glyph = L"info";
    state.color = kStatusColor;
    if (!status.problems.empty() || (status.title_found && !status.bindings_loaded)) state.badge = L"!";
    v.tiles.push_back(std::move(state));

    home_ = std::clamp(home_, 0, static_cast<int>(v.tiles.size()) - 1);
    v.tiles[static_cast<size_t>(home_)].selected = true;
    v.hint = widen(tr(lang, Text::HintHome));
}

void Menu::fill_app(PhoneView& v) {
    const Catalog& catalog = shop_.catalog();
    const Lang lang = shop_.language();
    v.screen = PhoneView::Screen::List;
    if (app_ >= catalog.apps.size()) return;
    const App& app = catalog.apps[app_];
    v.chrome = app.web ? PhoneView::Chrome::Web : PhoneView::Chrome::App;
    v.title = widen(app.name);
    v.subtitle = widen(app.tagline);
    v.address = widen(app.address);
    v.glyph = widen(app.glyph);
    v.icon = widen(app.icon);
    v.accent = app.color;
    if (app.categories.size() > 1) {
        for (const Category& category : app.categories) v.tabs.push_back(widen(category.name));
    }
    tab_ = std::clamp(tab_, 0, std::max(0, static_cast<int>(app.categories.size()) - 1));
    v.tab = tab_;
    if (!app.categories.empty()) {
        for (size_t index : app.categories[static_cast<size_t>(tab_)].items) {
            const Item& item = catalog.items[index];
            PhoneCard card;
            card.title = widen(item.name);
            card.subtitle = widen(item.subtitle);
            card.image = widen(item.image);
            card.glyph = widen(item.glyph);
            card.color = app.color;
            if (shop_.owns(item.id)) {
                card.right = widen(tr(lang, Text::Owned));
                card.good = true;
            } else {
                card.right = widen(format_money(item.price, catalog.currency));
                card.dim = !shop_.blocked(item, true).empty();
            }
            v.cards.push_back(std::move(card));
        }
    }
    v.empty = widen(tr(lang, Text::Empty));
    v.hint = widen(tr(lang, v.tabs.empty() ? Text::HintList : Text::HintTabs));
}

void Menu::fill_owned(PhoneView& v) {
    const Catalog& catalog = shop_.catalog();
    const Lang lang = shop_.language();
    v.screen = PhoneView::Screen::List;
    v.title = widen(tr(lang, Text::MyItems));
    v.glyph = L"key";
    v.accent = kOwnedColor;
    for (const Owned& owned : shop_.owned()) {
        PhoneCard card;
        const Item* item = catalog.find(owned.id);
        const std::string day = owned.bought_at.substr(0, std::min<size_t>(10, owned.bought_at.size()));
        if (!item) {
            // Bought from a catalog that no longer lists it: still the player's.
            card.title = widen(owned.id);
            card.subtitle = widen(tr(lang, Text::NotInCatalog));
            card.glyph = L"tag";
            card.dim = true;
        } else {
            const App& app = catalog.apps[item->app];
            card.title = widen(item->name);
            card.subtitle = widen(app.name + (day.empty() ? "" : " · " + day));
            card.image = widen(item->image);
            card.glyph = widen(item->glyph);
            card.color = app.color;
        }
        card.right = widen(format_money(owned.price, catalog.currency));
        card.good = true;
        v.cards.push_back(std::move(card));
    }
    v.empty = widen(tr(lang, Text::NothingOwned));
    v.hint = widen(tr(lang, Text::HintList));
}

void Menu::fill_status(PhoneView& v, const Status& status) {
    const Catalog& catalog = shop_.catalog();
    const Lang lang = shop_.language();
    v.screen = PhoneView::Screen::List;
    v.title = widen(tr(lang, Text::ModStatus));
    v.subtitle = widen(std::string("VodkaShop ") + VMOD_VERSION);
    v.glyph = L"info";
    v.accent = kStatusColor;

    std::string build = status.title_found ? status.build : std::string(tr(lang, Text::WaitingForGame));
    if (!status.build_label.empty()) build = status.build_label + " · " + build;
    v.cards.push_back(line(tr(lang, Text::Build), build));
    PhoneCard tick = line(tr(lang, Text::Tick), tr(lang, status.tick_running ? Text::TickOn : Text::TickOff));
    tick.good = status.tick_running;
    v.cards.push_back(std::move(tick));
    v.cards.push_back(line(tr(lang, Text::Slot), status.slot));
    v.cards.push_back(line(tr(lang, Text::Items), std::to_string(catalog.items.size())));
    if (status.title_found && !status.bindings_loaded) {
        PhoneCard missing = line(tr(lang, Text::NoBuildFile), "", status.build + ".json");
        missing.dim = true;
        v.cards.push_back(std::move(missing));
    } else if (status.problems.empty()) {
        PhoneCard fine = line(tr(lang, Text::NoProblems), "OK");
        fine.good = true;
        v.cards.push_back(std::move(fine));
    } else {
        v.cards.push_back(line(tr(lang, Text::Problems), std::to_string(status.problems.size())));
        for (const std::string& problem : status.problems) {
            // "function "x": not found yet (...)": the name, then the rest under it.
            const size_t colon = problem.find(": ");
            PhoneCard card = colon == std::string::npos ? line(problem, "")
                                                        : line(problem.substr(0, colon), "", problem.substr(colon + 2));
            card.dim = true;
            v.cards.push_back(std::move(card));
        }
    }
    rows_ = static_cast<int>(v.cards.size());
    v.hint = widen(tr(lang, Text::HintList));
}

void Menu::fill_detail(PhoneView& v, const Status& status) {
    const Catalog& catalog = shop_.catalog();
    const Lang lang = shop_.language();
    v.screen = PhoneView::Screen::Detail;
    const Item* item = catalog.find(item_);
    if (!item) {
        v.title = widen(item_);
        v.buttons.push_back(button(tr(lang, Text::Back), false, true));
        buttons_ = 1;
        return;
    }
    const App& app = catalog.apps[item->app];
    v.chrome = app.web ? PhoneView::Chrome::Web : PhoneView::Chrome::App;
    v.title = widen(app.name);
    v.address = widen(app.address.empty() ? std::string() : app.address + "/" + slug(item->id));
    v.glyph = widen(app.glyph);
    v.icon = widen(app.icon);
    v.accent = app.color;

    const bool owned = shop_.owns(item->id);
    const std::string price = format_money(item->price, catalog.currency);
    v.hero.title = widen(item->name);
    v.hero.subtitle = widen(item->subtitle);
    v.hero.image = widen(item->image);
    v.hero.glyph = widen(item->glyph);
    v.hero.color = app.color;
    v.hero.right = widen(owned ? std::string(tr(lang, Text::Owned)) : price);
    v.hero.good = owned;
    v.body = widen(item->description);

    const std::string why = shop_.blocked(*item, !owned);
    if (!owned) {
        v.buttons.push_back(button(std::string(tr(lang, Text::BuyFor)) + " " + price, true, false, !why.empty()));
    } else if (item->redeliver) {
        v.buttons.push_back(button(tr(lang, item->type == "vehicle" ? Text::CallButton : Text::UnlockButton), true,
                                   false, !why.empty()));
    }
    if (!v.buttons.empty() && !why.empty()) {
        v.note = widen(why);
        v.note_bad = true;
    }
    v.buttons.push_back(button(tr(lang, Text::Back), false, false));
    buttons_ = static_cast<int>(v.buttons.size());
    button_ = std::clamp(button_, 0, buttons_ - 1);
    v.buttons[static_cast<size_t>(button_)].selected = !sheet_;

    if (sheet_) {
        v.sheet = true;
        v.sheet_title = widen(item->name);
        std::string text = std::string(tr(lang, Text::BuyFor)) + " " + price + "?";
        if (status.money_known) {
            text +=
                std::string(" ") + tr(lang, Text::YouHave) + " " + format_money(status.money, catalog.currency) + ".";
        }
        v.sheet_text = widen(text);
        v.sheet_buttons.push_back(button(tr(lang, Text::Yes), true, sheet_button_ == 0));
        v.sheet_buttons.push_back(button(tr(lang, Text::No), false, sheet_button_ == 1));
    }
    v.hint = widen(tr(lang, Text::HintDetail));
}

PhoneView Menu::view() {
    const Status status = shop_.status();
    const uint64_t now = GetTickCount64();

    if (status.result_seq != seen_result_) {
        seen_result_ = status.result_seq;
        // Old news is not announced: something that finished while the phone
        // was away shows on its page, not as a notification.
        if (now - status.result_at < 8000) toast(status.last_message, !status.last_ok);
    }
    // The money on show follows what the player earns and spends in the game.
    if (open_ && now - money_asked_ > 2000) {
        shop_.request_money();
        money_asked_ = now;
    }

    PhoneView v;
    switch (page_) {
        case Page::Home: fill_home(v, status); break;
        case Page::App: fill_app(v); break;
        case Page::Owned: fill_owned(v); break;
        case Page::Status: fill_status(v, status); break;
        case Page::Detail: fill_detail(v, status); break;
    }
    if (page_ != Page::Home && status.money_known) {
        v.balance = widen(format_money(status.money, shop_.catalog().currency));
    }
    if (v.screen == PhoneView::Screen::List && !v.cards.empty()) {
        row_ = std::clamp(row_, 0, static_cast<int>(v.cards.size()) - 1);
        v.cards[static_cast<size_t>(row_)].selected = true;
    }
    if (now < toast_until_) {
        v.toast = widen(toast_);
        v.toast_bad = toast_bad_;
    }
    return v;
}

std::string Menu::dump() {
    using vmod::narrow;
    const PhoneView v = view();
    auto buttons = [](const std::vector<PhoneButton>& list) {
        std::string out;
        for (const PhoneButton& b : list) {
            out +=
                std::string(b.selected ? "> " : "  ") + "(" + narrow(b.label) + ")" + (b.dim ? "  (dim)" : "") + "\n";
        }
        return out;
    };
    std::string out;
    switch (v.screen) {
        case PhoneView::Screen::Home:
            out = "[home] " + narrow(v.title) + " | " + narrow(v.subtitle) + "\n";
            for (const PhoneTile& t : v.tiles) {
                out += std::string(t.selected ? "> " : "  ") + narrow(t.label);
                if (!t.badge.empty()) out += " (" + narrow(t.badge) + ")";
                out += "\n";
            }
            break;
        case PhoneView::Screen::List:
            out = std::string(v.chrome == PhoneView::Chrome::Web ? "[web] " : "[app] ") + narrow(v.title);
            if (!v.address.empty()) out += " | " + narrow(v.address);
            if (!v.balance.empty()) out += " | " + narrow(v.balance);
            out += "\n";
            if (!v.tabs.empty()) {
                out += "tabs:";
                for (size_t k = 0; k < v.tabs.size(); ++k) {
                    out += static_cast<int>(k) == v.tab ? " [" + narrow(v.tabs[k]) + "]" : " " + narrow(v.tabs[k]);
                }
                out += "\n";
            }
            for (const PhoneCard& c : v.cards) {
                out += std::string(c.selected ? "> " : "  ") + narrow(c.title);
                if (c.compact && !c.subtitle.empty()) out += ": " + narrow(c.subtitle);
                if (!c.right.empty()) out += "  [" + narrow(c.right) + "]";
                if (c.dim) out += "  (dim)";
                out += "\n";
            }
            if (v.cards.empty()) out += "  (" + narrow(v.empty) + ")\n";
            break;
        case PhoneView::Screen::Detail:
            out = std::string(v.chrome == PhoneView::Chrome::Web ? "[web detail] " : "[app detail] ") + narrow(v.title);
            if (!v.address.empty()) out += " | " + narrow(v.address);
            out += "\n  " + narrow(v.hero.title) + "  [" + narrow(v.hero.right) + "]\n";
            if (!v.body.empty()) out += "  text: " + narrow(v.body) + "\n";
            if (!v.note.empty()) out += "  note: " + narrow(v.note) + "\n";
            out += buttons(v.buttons);
            if (v.sheet) {
                out += "sheet: " + narrow(v.sheet_title) + " | " + narrow(v.sheet_text) + "\n";
                out += buttons(v.sheet_buttons);
            }
            break;
    }
    if (!v.toast.empty()) out += std::string(v.toast_bad ? "! " : "* ") + narrow(v.toast) + "\n";
    return out;
}

}  // namespace shop
