// The phone's screens and what the keys do on each.
//
//   Home      the shops as apps, plus "My items" and "Mod status"
//   App       one shop: its items as cards, in tabs when it has categories
//   Detail    one item: picture, text, price, and the button that buys it
//             (a sheet asks once more before money is spent)
//   Owned     what the player has bought
//   Status    what the mod found in this build of the game, and what it misses
#pragma once

#include <cstdint>
#include <string>

#include "shop.h"
#include "vmod/phone.h"
#include "vmod/ui.h"

namespace shop {

class Menu {
public:
    explicit Menu(Shop& shop) : shop_(shop) {}

    /// How many apps the home screen shows in a row (the theme's "columns").
    void set_columns(int columns) { columns_ = columns < 2 ? 2 : columns; }

    bool open() const { return open_; }
    void handle(vmod::Nav nav);
    /// Whether the phone was last closed by going back from its home screen
    /// (and not put away by its own key). Asking clears it.
    bool take_left_by_back() {
        const bool was = left_by_back_;
        left_by_back_ = false;
        return was;
    }
    /// Takes the notification off the screen before its time is up.
    void dismiss() {
        seen_result_ = shop_.status().result_seq;
        toast_until_ = 0;
    }
    /// The screen as it should be drawn now.
    vmod::PhoneView view();
    /// The same as plain text, one line per row (tests, the Exec interface).
    std::string dump();

private:
    enum class Page { Home, App, Owned, Status, Detail };

    int home_count() const;
    int list_count() const;
    const Item* list_item(int row) const;
    void select();
    void back();
    void toast(const std::string& message, bool bad);
    void fill_home(vmod::PhoneView& v, const Status& status);
    void fill_app(vmod::PhoneView& v);
    void fill_owned(vmod::PhoneView& v);
    void fill_status(vmod::PhoneView& v, const Status& status);
    void fill_detail(vmod::PhoneView& v, const Status& status);

    Shop& shop_;
    int columns_ = 3;
    bool open_ = false;
    bool left_by_back_ = false;
    Page page_ = Page::Home;
    int home_ = 0;             // the chosen app on the home screen
    size_t app_ = 0;           // the app that is open
    int tab_ = 0;
    int row_ = 0;              // the chosen row of the list in view
    int rows_ = 1;             // how many rows that list has (set when drawn)
    Page detail_from_ = Page::App;
    std::string item_;         // the item on the detail page
    int button_ = 0;
    int buttons_ = 2;
    bool sheet_ = false;
    int sheet_button_ = 1;

    std::string toast_;
    bool toast_bad_ = false;
    uint64_t toast_until_ = 0;
    uint64_t seen_result_ = 0;
    uint64_t money_asked_ = 0;
};

}  // namespace shop
