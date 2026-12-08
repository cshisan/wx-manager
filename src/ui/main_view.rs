use super::*;
use crate::{
    app::{Connection, Dialog, Manager, Message, NoticeKind, Page, Popup, launch_count},
    config::Theme,
};
use windows_reactor::*;

pub(crate) fn icon_button(app: &Manager, symbol: Symbol, id: &str, label: &str) -> Button {
    button(app, "")
        .style(ButtonStyle::Subtle)
        .background(palette(app).background)
        .height(CONTROL_HEIGHT)
        .width(CONTROL_HEIGHT)
        .padding(SPACE_12 - STROKE_WIDTH)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .content(icon(symbol, ICON_SIZE).tooltip(label))
        .automation_id(id)
        .automation_name(label)
}

pub(crate) fn view(app: &Manager, context: &mut ViewContext<Manager>) -> View {
    context.window_title("微信管理器");
    context.window_visuals(
        WindowVisuals::new()
            .icon(app.icon.to_string_lossy().into_owned())
            .client_size(app.initial_size.0, app.initial_size.1)
            .theme(match app.theme() {
                Theme::System => WindowTheme::System,
                Theme::Light => WindowTheme::Light,
                Theme::Dark => WindowTheme::Dark,
            })
            .constraints(WindowConstraints {
                min_width: Some(960.0_f64.min(app.initial_size.0)),
                min_height: Some(640.0_f64.min(app.initial_size.1)),
                ..Default::default()
            }),
    );
    context.on_window_size(context.callback(|size: WindowSize| Message::Resize(size.width)));
    let escape = context.callback(|()| Message::Escape);
    let rename = context.callback(|()| Message::OpenRename);
    let settings = context.callback(|()| Message::Settings);
    let content = match app.page {
        Page::Settings => super::settings::view(app, context),
        Page::Picker => super::picker::view(app, context),
        Page::Content => empty(app, context),
    };
    let body: Vec<View> = vec![
        Grid::new()
            .children((Grid::new()
                .automation_id("workspace.viewport")
                .automation_name("微信内容区")
                .element_ref(&app.viewport)
                .children([content]),))
            .into(),
    ];
    let popup: View = if let Some(popup) = app.popup {
        Grid::new()
            .grid_column_span(2)
            .grid_row_span(2)
            .children((
                Border::new()
                    .background(Color::argb(0, 0, 0, 0))
                    .on_pointer_pressed(
                        context.callback(|_: PointerEventInfo| Message::DismissPopup),
                    ),
                popup_panel(popup, app, context),
            ))
            .into()
    } else {
        Grid::new().into()
    };
    let navigation: View = if app.page == Page::Settings {
        Grid::new().into()
    } else {
        Grid::new()
            .grid_row_span(2)
            .children((
                Border::new()
                    .grid_row_span(2)
                    .automation_id("navigation")
                    .automation_name("导航栏")
                    .background(palette(app).sidebar)
                    .content(
                        Grid::new()
                            .rows([GridLength::Pixel(SIDEBAR_HEADER_HEIGHT), GridLength::STAR])
                            .children((
                                sidebar_heading(app, context),
                                Border::new().grid_row(1).content(sidebar(app, context)),
                            )),
                    ),
                Border::new()
                    .grid_row_span(2)
                    .width(STROKE_WIDTH)
                    .margin(Thickness::new(
                        app.sidebar_width() - STROKE_WIDTH,
                        0.0,
                        0.0,
                        0.0,
                    ))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .background(palette(app).separator)
                    .is_hit_test_visible(false),
            ))
            .into()
    };
    let root: View = Border::new()
        .on_preview_key_down(RoutedCallback::new(move |event: KeyEventInfo| {
            if event.key == VirtualKey::ESCAPE {
                escape.call(());
                return false;
            }
            if event.key == VirtualKey(0xBC) && event.modifiers.contains(InputModifiers::CONTROL) {
                settings.call(());
                return true;
            }
            if event.key == VirtualKey(0x71) {
                rename.call(());
                return true;
            }
            false
        }))
        .content(
            Grid::new()
                .background(palette(app).background)
                .rows([GridLength::Pixel(TITLE_HEIGHT), GridLength::STAR])
                .columns([GridLength::Pixel(app.sidebar_width()), GridLength::STAR])
                .children((
                    TitleBar::new()
                        .grid_column(1)
                        .height(TITLE_HEIGHT)
                        .vertical_alignment(VerticalAlignment::Top)
                        .preferred_height(WindowTitleBarHeight::Tall)
                        .left_header(if app.page == Page::Settings {
                            StackPanel::new()
                                .orientation(Orientation::Horizontal)
                                .spacing(SPACE_8)
                                .margin(Thickness::new(
                                    ((app.viewport_size.0
                                        - settings_content_width(app.viewport_size.0))
                                        / 2.0)
                                        .max(SPACE_24),
                                    0.0,
                                    0.0,
                                    0.0,
                                ))
                                .children((
                                    icon_button(app, Symbol::Back, "settings.back", "返回工作台")
                                        .on_click(context.callback(|()| Message::Back)),
                                    body_text(app, "设置")
                                        .automation_id("workspace.title")
                                        .font_size(FONT_SECTION)
                                        .font_weight(FontWeight::SEMI_BOLD)
                                        .vertical_alignment(VerticalAlignment::Center),
                                ))
                                .into()
                        } else {
                            workspace_heading(app)
                        })
                        .right_header(header(app, context)),
                    Grid::new().grid_column(1).grid_row(1).children(body),
                    navigation,
                    Border::new()
                        .grid_column(1)
                        .height(STROKE_WIDTH)
                        .background(palette(app).separator)
                        .vertical_alignment(VerticalAlignment::Bottom)
                        .is_hit_test_visible(false),
                    popup,
                    Border::new()
                        .grid_column_span(2)
                        .grid_row_span(2)
                        .content(notice(app, context)),
                )),
        )
        .into();
    root.content_dialog(dialog(app, context))
}

fn workspace_heading(app: &Manager) -> View {
    let colors = palette(app);
    let compact = app.sidebar_compact();
    let mut children: Vec<View> = vec![
        body_text(app, page_title(app))
            .automation_id("workspace.title")
            .font_size(FONT_TOOLBAR)
            .font_weight(FontWeight::SEMI_BOLD)
            .max_width(if compact { 160.0 } else { 200.0 })
            .text_wrapping(TextWrapping::NoWrap)
            .text_trimming(TextTrimming::CharacterEllipsis)
            .vertical_alignment(VerticalAlignment::Center)
            .tooltip(page_title(app)),
    ];
    if app.page == Page::Content
        && let Some(item) = app.current()
    {
        let attached = item.connection == Connection::Attached;
        children.push(
            badge(
                if attached {
                    "已嵌入"
                } else {
                    item.connection.label()
                },
                if attached {
                    colors.success
                } else {
                    colors.secondary
                },
                if attached {
                    colors.success_surface
                } else {
                    colors.muted_surface
                },
            )
            .automation_id("workspace.connection")
            .automation_name(if attached {
                "已嵌入"
            } else {
                item.connection.label()
            })
            .into(),
        );
    }
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(SPACE_8)
        .margin(Thickness::new(
            SPACE_32,
            -CAPTION_OPTICAL_OFFSET,
            SPACE_32,
            CAPTION_OPTICAL_OFFSET,
        ))
        .children(children)
        .into()
}

fn sidebar_heading(app: &Manager, context: &ViewContext<Manager>) -> View {
    let compact = app.sidebar_compact();
    let toggle = icon_button(
        app,
        Symbol::OpenPane,
        "nav.toggle",
        if compact {
            "展开导航栏"
        } else {
            "收起导航栏"
        },
    )
    .background(palette(app).sidebar)
    .padding(SPACE_12 - STROKE_WIDTH)
    .content(
        Grid::new()
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .children((
                Border::new()
                    .width(ICON_SIZE)
                    .height(ICON_SIZE)
                    .corner_radius(SPACE_4 / 2.0)
                    .border_thickness(STROKE_WIDTH)
                    .border_brush(palette(app).secondary)
                    .vertical_alignment(VerticalAlignment::Center),
                Border::new()
                    .width(STROKE_WIDTH)
                    .height(ICON_SIZE - STROKE_WIDTH * 2.0)
                    .margin(Thickness::new(SPACE_4 + STROKE_WIDTH, 0.0, 0.0, 0.0))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .vertical_alignment(VerticalAlignment::Center)
                    .background(palette(app).secondary),
            ))
            .tooltip(if compact {
                "展开导航栏"
            } else {
                "收起导航栏"
            }),
    )
    .vertical_alignment(VerticalAlignment::Center)
    .on_click(context.callback(|()| Message::ToggleSidebar));
    let top = if compact {
        Grid::new()
            .min_height(CONTROL_HEIGHT)
            .margin(Thickness::xy(SPACE_12, 0.0))
            .children((toggle.horizontal_alignment(HorizontalAlignment::Right),))
    } else {
        Grid::new()
            .min_height(CONTROL_HEIGHT)
            .margin(Thickness::xy(SPACE_12, 0.0))
            .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .children((
                Border::new()
                    .opacity(app.sidebar_content_opacity())
                    .automation_id("navigation.logo")
                    .automation_name("微信管理器标志")
                    .width(SPACE_32)
                    .height(SPACE_32)
                    .margin(Thickness::new(SPACE_12, 0.0, SPACE_8, 0.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(
                        BitmapIcon::new()
                            .uri_source("ms-appx:///tray-message.png")
                            .expect("static logo URI")
                            .show_as_monochrome(true)
                            .width(SPACE_32)
                            .height(SPACE_32)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    ),
                button_text("微信管理器")
                    .opacity(app.sidebar_content_opacity())
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .automation_id("navigation.brand")
                    .grid_column(1)
                    .font_size(FONT_SECTION)
                    .margin(Thickness::new(
                        0.0,
                        -BRAND_TEXT_OPTICAL_OFFSET,
                        SPACE_4,
                        BRAND_TEXT_OPTICAL_OFFSET,
                    ))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .vertical_alignment(VerticalAlignment::Center),
                toggle.grid_column(2),
            ))
    };
    top.width(app.sidebar_width() - SPACE_24).into()
}

fn sidebar(app: &Manager, context: &ViewContext<Manager>) -> View {
    let compact = app.sidebar_compact();
    let heading_height = CONTROL_HEIGHT + SPACE_12 + SPACE_4 * app.sidebar_expansion();
    let footer_min_height = sidebar_actions_height(app) + SIDEBAR_FOOTER_PADDING * 2.0;
    let summary = format!(
        "已嵌入 {} / {}",
        app.containers
            .iter()
            .filter(|item| item.connection == Connection::Attached)
            .count(),
        app.containers.len()
    );
    let add: View = if compact {
        icon_button(app, Symbol::Add, "container.add", "新建窗口位")
            .background(palette(app).sidebar)
            .margin(Thickness::new(SPACE_12, SPACE_4, SPACE_12, SPACE_8))
            .is_enabled(!app.picking && app.containers.len() < 50)
            .on_click(context.callback(|()| Message::Add))
            .into()
    } else {
        Grid::new()
            .min_height(NAV_ROW_HEIGHT)
            .margin(Thickness::xy(SPACE_12, SPACE_4))
            .columns([GridLength::STAR, GridLength::Auto])
            .children((
                StackPanel::new()
                    .spacing(SPACE_4)
                    .margin(Thickness::new(SPACE_32 + SPACE_4, 0.0, 0.0, 0.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        body_text(app, "窗口位")
                            .font_size(FONT_CAPTION)
                            .foreground(palette(app).secondary),
                        body_text(app, &summary)
                            .font_size(FONT_CAPTION)
                            .foreground(palette(app).subtle)
                            .automation_id("workspace.summary")
                            .automation_name(&summary),
                    )),
                icon_button(app, Symbol::Add, "container.add", "新建窗口位")
                    .background(palette(app).sidebar)
                    .grid_column(1)
                    .is_enabled(!app.picking && app.containers.len() < 50)
                    .on_click(context.callback(|()| Message::Add)),
            ))
            .into()
    };
    let list_inset = SPACE_4 + SPACE_8 * app.sidebar_expansion();
    let items = app.containers.iter().enumerate().map(|(index, item)| {
        let colors = palette(app);
        let selected = app.selected == Some(item.id);
        let foreground = colors.text;
        let label = format!("{} · {}", item.name, item.connection.label());
        let text: View = if compact {
            StackPanel::new()
                .spacing(0.0)
                .width(COMPACT_CONTENT_WIDTH)
                .horizontal_alignment(HorizontalAlignment::Center)
                .children((
                    TextBlock::new()
                        .automation_id(format!("container.number.{}", item.id))
                        .text((index + 1).to_string())
                        .text_alignment(TextAlignment::Center)
                        .foreground(foreground)
                        .font_family("Segoe UI")
                        .font_size(FONT_NAV)
                        .font_weight(FontWeight::NORMAL),
                    TextBlock::new()
                        .automation_id(format!("container.state.{}", item.id))
                        .text(match item.connection {
                            Connection::Attached => "已连",
                            Connection::Empty => "空闲",
                            Connection::Disconnected => "断开",
                        })
                        .text_alignment(TextAlignment::Center)
                        .font_size(FONT_CAPTION)
                        .foreground(colors.subtle),
                ))
                .into()
        } else {
            Grid::new()
                .columns([
                    GridLength::Pixel(NAV_GLYPH_SLOT),
                    GridLength::STAR,
                    GridLength::Auto,
                ])
                .min_height(SPACE_32)
                .children((
                    Border::new()
                        .automation_id(format!("container.dot.{}", item.id))
                        .width(SPACE_8)
                        .height(SPACE_8)
                        .corner_radius(SPACE_4)
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .vertical_alignment(VerticalAlignment::Center)
                        .background(if item.connection == Connection::Attached {
                            colors.success
                        } else {
                            colors.subtle
                        }),
                    TextBlock::new()
                        .grid_column(1)
                        .automation_id(format!("container.name.{}", item.id))
                        .text(&item.name)
                        .font_size(FONT_NAV)
                        .foreground(foreground)
                        .text_wrapping(TextWrapping::NoWrap)
                        .text_trimming(TextTrimming::CharacterEllipsis)
                        .vertical_alignment(VerticalAlignment::Center)
                        .font_family("Segoe UI")
                        .font_weight(FontWeight::NORMAL),
                    Border::new()
                        .grid_column(2)
                        .margin(Thickness::new(SPACE_8, 0.0, 0.0, 0.0))
                        .vertical_alignment(VerticalAlignment::Center)
                        .min_height(SPACE_24)
                        .padding(Thickness::xy(SPACE_8, 0.0))
                        .corner_radius(SPACE_4)
                        .automation_id(format!("container.badge.{}", item.id))
                        .automation_name(if item.connection == Connection::Attached {
                            "已嵌入"
                        } else {
                            "未连接"
                        })
                        .background(if item.connection == Connection::Attached {
                            colors.success_surface
                        } else {
                            colors.surface
                        })
                        .border_thickness(STROKE_WIDTH)
                        .border_brush(colors.separator)
                        .content(
                            TextBlock::new()
                                .automation_id(format!("container.state.{}", item.id))
                                .text(if item.connection == Connection::Attached {
                                    "已嵌入"
                                } else {
                                    "未连接"
                                })
                                .font_size(FONT_BADGE)
                                .vertical_alignment(VerticalAlignment::Center)
                                .foreground(if item.connection == Connection::Attached {
                                    colors.success
                                } else {
                                    colors.subtle
                                }),
                        ),
                ))
                .into()
        };
        ListBoxItem::new()
            .min_height(NAV_ROW_HEIGHT)
            .tag(index.to_string())
            .is_selected(app.selected == Some(item.id))
            .transitions([])
            .content(
                Border::new()
                    .min_height(NAV_ROW_HEIGHT)
                    .width(app.sidebar_width() - list_inset * 2.0)
                    // Compensate the locked ListBoxItem template's padding and border.
                    .margin(Thickness::new(
                        -SPACE_12,
                        -SPACE_8 - STROKE_WIDTH,
                        -SPACE_12,
                        -SPACE_12,
                    ))
                    .background(colors.sidebar)
                    .on_pointer_entered(
                        context.callback(move |_: PointerEventInfo| {
                            Message::HoverNavigation(Some(index))
                        }),
                    )
                    .on_pointer_exited(
                        context.callback(|_: PointerEventInfo| Message::HoverNavigation(None)),
                    )
                    .automation_id(format!("container.item.{}", item.id))
                    .automation_name(&label)
                    .content(
                        Grid::new()
                            .width(app.sidebar_width() - list_inset * 2.0)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .children([
                                navigation_surface(app, index),
                                navigation_hover_surface(app, index, selected).into(),
                                moving_navigation_button(app, selected)
                                    .height(CONTROL_HEIGHT)
                                    .margin(Thickness::xy(0.0, SPACE_4))
                                    .padding(Thickness::xy(
                                        if compact {
                                            SPACE_4
                                        } else {
                                            SPACE_12 - STROKE_WIDTH
                                        },
                                        0.0,
                                    ))
                                    .horizontal_alignment(HorizontalAlignment::Stretch)
                                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                                    .automation_id(format!("container.select.{}", item.id))
                                    .automation_name(&label)
                                    .content(
                                        Border::new()
                                            .opacity(app.sidebar_content_opacity())
                                            .content(text),
                                    )
                                    .on_click(
                                        context.callback(move |()| Message::Select(Some(index))),
                                    )
                                    .into(),
                            ]),
                    )
                    .tooltip(&label),
            )
    });
    let list = ListBox::new()
        .vertical_alignment(VerticalAlignment::Top)
        .max_height(
            (app.viewport_size.1 + TITLE_HEIGHT
                - SIDEBAR_HEADER_HEIGHT
                - heading_height
                - footer_min_height
                - SPACE_8)
                .max(0.0),
        )
        .transitions([])
        .automation_id("containers")
        .margin(Thickness::new(list_inset, 0.0, list_inset, SPACE_8))
        .is_enabled(!app.picking)
        .items(items.map(View::from).collect::<Vec<_>>())
        .on_selected_tag_changed(context.callback(|tag: Option<std::rc::Rc<str>>| {
            Message::Select(tag.as_deref().and_then(|tag| tag.parse().ok()))
        }));
    let mut footer_resources = button_resources(app);
    if !app.appearance.high_contrast {
        for key in [
            "ButtonBorderBrush",
            "ButtonBorderBrushPointerOver",
            "ButtonBorderBrushPressed",
            "ButtonBorderBrushDisabled",
        ] {
            footer_resources = footer_resources.set(key, Color::argb(0, 0, 0, 0));
        }
    }
    let launch: View = if compact {
        icon_button(app, Symbol::Play, "launch.options", "本次启动数量")
            .style(ButtonStyle::Default)
            .resource_overrides(footer_resources.clone())
            .corner_radius(RADIUS_CARD)
            .background(palette(app).surface)
            .is_enabled(!app.launching)
            .on_click(context.callback(|()| Message::Popup(Popup::Launch)))
            .into()
    } else {
        Grid::new()
            .automation_id("launch.group")
            .automation_name("启动微信")
            .columns([GridLength::STAR, GridLength::Pixel(LAUNCH_COUNT_WIDTH)])
            .children((
                button(app, "")
                    .resource_overrides(footer_resources.clone())
                    .corner_radius(CornerRadius::new(
                        CONTROL_HEIGHT / 2.0,
                        0.0,
                        0.0,
                        CONTROL_HEIGHT / 2.0,
                    ))
                    .height(CONTROL_HEIGHT)
                    .padding(Thickness::xy(SPACE_12, SPACE_4))
                    .background(palette(app).surface)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .content(
                        StackPanel::new()
                            .orientation(Orientation::Horizontal)
                            .spacing(SPACE_8)
                            .margin(Thickness::new(
                                0.0,
                                -TEXT_OPTICAL_OFFSET,
                                0.0,
                                TEXT_OPTICAL_OFFSET,
                            ))
                            .children((
                                icon(Symbol::Play, ICON_SIZE),
                                button_text(if app.launching { "启动中" } else { "启动" }),
                            )),
                    )
                    .automation_name("启动微信：使用默认数量")
                    .automation_id("launch.default")
                    .is_enabled(!app.launching)
                    .on_click(context.callback(|()| Message::Launch(None))),
                button(app, "")
                    .resource_overrides(footer_resources.clone())
                    .grid_column(1)
                    .corner_radius(CornerRadius::new(
                        0.0,
                        CONTROL_HEIGHT / 2.0,
                        CONTROL_HEIGHT / 2.0,
                        0.0,
                    ))
                    .height(CONTROL_HEIGHT)
                    .padding(Thickness::xy(SPACE_4, SPACE_4))
                    .background(palette(app).surface)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .content(
                        StackPanel::new()
                            .orientation(Orientation::Horizontal)
                            .spacing(SPACE_4)
                            .margin(Thickness::new(
                                0.0,
                                -TEXT_OPTICAL_OFFSET,
                                0.0,
                                TEXT_OPTICAL_OFFSET,
                            ))
                            .children((
                                button_text(format!("{}个", app.config.launch_count)),
                                button_text("▾"),
                            )),
                    )
                    .automation_name(format!(
                        "默认{}个，调整本次启动数量",
                        app.config.launch_count
                    ))
                    .automation_id("launch.options")
                    .is_enabled(!app.launching)
                    .on_click(context.callback(|()| Message::Popup(Popup::Launch))),
            ))
            .into()
    };
    let settings = icon_button(app, Symbol::Setting, "settings.open", "设置 (Ctrl+,)")
        .style(ButtonStyle::Default)
        .resource_overrides(footer_resources)
        .corner_radius(RADIUS_CARD)
        .background(palette(app).muted_surface)
        .on_click(context.callback(|()| Message::Settings));
    Grid::new()
        .rows([GridLength::Auto, GridLength::Auto, GridLength::STAR])
        .children((
            Border::new()
                .height(heading_height)
                .opacity(app.sidebar_content_opacity())
                .content(add),
            list.grid_row(1),
            Grid::new()
                .grid_row(2)
                .element_ref(&app.navigation_footer)
                .min_height(footer_min_height)
                .opacity(app.sidebar_content_opacity())
                .children((Border::new()
                    .automation_id("navigation.footer")
                    .automation_name("导航页脚")
                    .content(
                        Grid::new()
                            .margin(Thickness::xy(SPACE_12, SIDEBAR_FOOTER_PADDING))
                            .vertical_alignment(VerticalAlignment::Center)
                            .rows(if compact {
                                vec![
                                    GridLength::Auto,
                                    GridLength::Pixel(SPACE_8),
                                    GridLength::Auto,
                                ]
                            } else {
                                vec![GridLength::Auto]
                            })
                            .columns(if compact {
                                vec![GridLength::STAR]
                            } else {
                                vec![
                                    GridLength::STAR,
                                    GridLength::Pixel(SPACE_8),
                                    GridLength::Auto,
                                ]
                            })
                            .children((
                                launch,
                                settings
                                    .grid_row(if compact { 2 } else { 0 })
                                    .grid_column(if compact { 0 } else { 2 }),
                            )),
                    ),)),
        ))
        .into()
}

fn page_title(app: &Manager) -> String {
    match app.page {
        Page::Settings => "设置".into(),
        Page::Picker => "连接微信窗口".into(),
        Page::Content => app
            .current()
            .map_or_else(|| "工作台".into(), |item| item.name.clone()),
    }
}

fn header(app: &Manager, context: &ViewContext<Manager>) -> View {
    let mut children: Vec<View> = vec![];
    if app.page == Page::Content && app.current().is_some() {
        let attached = app
            .current()
            .is_some_and(|item| item.connection == Connection::Attached);
        if attached || app.pinned {
            children.push(
                (if app.pinned {
                    accent_button(app, "")
                } else {
                    button(app, "")
                })
                .content(toolbar_label(
                    Symbol::Pin,
                    if app.pinned { "已置顶" } else { "置顶" },
                ))
                .min_height(TOOL_BUTTON_SIZE)
                .height(TOOL_BUTTON_SIZE)
                .padding(Thickness::xy(SPACE_12, SPACE_4))
                .automation_id("window.pin")
                .automation_name(if app.pinned {
                    "取消置顶"
                } else {
                    "置顶管理器"
                })
                .on_click(context.callback(|()| Message::TogglePin))
                .into(),
            );
        }
        if attached {
            children.push(
                button(app, "")
                    .content(toolbar_label(Symbol::BackToWindow, "恢复到桌面"))
                    .min_height(TOOL_BUTTON_SIZE)
                    .height(TOOL_BUTTON_SIZE)
                    .padding(Thickness::xy(SPACE_12, SPACE_4))
                    .automation_id("window.detach")
                    .automation_name("恢复到桌面")
                    .on_click(context.callback(|()| Message::Detach))
                    .into(),
            );
        }
        children.push(
            icon_button(app, Symbol::Edit, "container.rename", "重命名窗口位")
                .on_click(context.callback(|()| Message::OpenRename))
                .into(),
        );
    }
    if app.page == Page::Content && app.current().is_some() {
        children.push(
            icon_button(app, Symbol::Delete, "container.remove", "移除窗口位")
                .on_click(context.callback(|()| Message::Remove))
                .into(),
        );
    }
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(SPACE_8)
        .height(CONTROL_HEIGHT)
        .margin(Thickness::new(
            0.0,
            -CAPTION_OPTICAL_OFFSET,
            // Keep an 8 DIP gap before the system-reserved caption area.
            SPACE_8 - TITLEBAR_DRAG_TAIL,
            CAPTION_OPTICAL_OFFSET,
        ))
        .children(children)
        .into()
}

fn notice(app: &Manager, context: &ViewContext<Manager>) -> View {
    if app.status.is_empty() || app.dialog.is_some() {
        return Grid::new().into();
    }
    let colors = palette(app);
    let light = app.theme() == crate::config::Theme::Light
        || (app.theme() == crate::config::Theme::System && !app.appearance.dark);
    let (label, glyph, color) = match app.notice_kind {
        NoticeKind::Success => ("成功", "\u{e930}", colors.success),
        NoticeKind::Information if light && !app.appearance.high_contrast => {
            ("信息", "\u{e946}", colors.accent_pressed)
        }
        NoticeKind::Information => ("信息", "\u{e946}", colors.focus),
        NoticeKind::Warning => ("警告", "\u{e7ba}", colors.warning),
        NoticeKind::Error => ("错误", "\u{ea39}", colors.error),
    };
    let status = app.status.clone();
    let surface = notice_surface(color, colors.surface);
    let actionable = app.launch_result && app.notice_kind == NoticeKind::Information;
    let border_width = if app.appearance.high_contrast {
        STROKE_WIDTH
    } else {
        0.0
    };
    let max_width =
        (app.viewport_size.0 + app.sidebar_width() - SPACE_16 * 2.0).clamp(0.0, NOTICE_WIDTH);
    let text_width = (max_width
        - border_width * 2.0
        - SPACE_12 * 2.0
        - SPACE_24
        - SPACE_8 * 2.0
        - TOOL_BUTTON_SIZE
        - if actionable {
            NOTICE_ACTION_WIDTH + SPACE_8
        } else {
            0.0
        })
    .max(0.0);
    let action: View = if actionable {
        let link: Brush = if app.appearance.high_contrast {
            ThemeBrush::Accent.into()
        } else {
            notice_link_color(!light).into()
        };
        button(app, "查看窗口")
            .style(ButtonStyle::TextLink)
            .content(
                Grid::new().children((
                    button_text("查看窗口")
                        .foreground(link)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .margin(Thickness::new(
                            0.0,
                            -TEXT_OPTICAL_OFFSET,
                            0.0,
                            TEXT_OPTICAL_OFFSET,
                        )),
                    Border::new()
                        .height(STROKE_WIDTH)
                        .vertical_alignment(VerticalAlignment::Bottom)
                        .background(link)
                        .is_hit_test_visible(false),
                )),
            )
            .min_height(TOOL_BUTTON_SIZE)
            .height(TOOL_BUTTON_SIZE)
            .width(NOTICE_ACTION_WIDTH)
            .padding(Thickness::xy(SPACE_8, 0.0))
            .margin(Thickness::new(SPACE_8, 0.0, 0.0, 0.0))
            .automation_name("查看可连接窗口")
            .automation_id("notice.action")
            .grid_column(2)
            .on_click(context.callback(|()| Message::ShowPicker))
            .tooltip("查看可连接窗口")
    } else {
        Grid::new().grid_column(2).into()
    };
    Grid::new()
        .grid_row_span(2)
        .max_width(max_width)
        .min_height(NOTICE_MIN_HEIGHT)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Top)
        .margin(Thickness::new(0.0, app.notice_top(), 0.0, 0.0))
        .element_ref(&app.notice_view)
        .automation_id("status")
        .automation_name(format!("{label}：{}", app.status))
        .automation_live_setting(AutomationLiveSetting::Polite)
        .children((Border::new()
            .opacity(app.notice_opacity)
            .corner_radius(app.notice_size.1.max(NOTICE_MIN_HEIGHT).min(max_width) / 2.0)
            .background(surface)
            .border_brush(colors.separator)
            .border_thickness(border_width)
            .padding(Thickness::xy(SPACE_12, SPACE_4))
            .content(
                Grid::new()
                    .columns([
                        GridLength::Pixel(SPACE_24 + SPACE_8),
                        GridLength::Auto,
                        GridLength::Auto,
                        GridLength::Pixel(TOOL_BUTTON_SIZE + SPACE_8),
                    ])
                    .children((
                        Border::new()
                            .automation_id("notice.icon")
                            .automation_name(label)
                            .width(SPACE_24)
                            .height(SPACE_24)
                            .horizontal_alignment(HorizontalAlignment::Left)
                            .vertical_alignment(VerticalAlignment::Center)
                            .content(
                                FontIcon::new()
                                    .glyph(glyph)
                                    .font_size(ICON_SIZE)
                                    .foreground(color)
                                    .horizontal_alignment(HorizontalAlignment::Center)
                                    .vertical_alignment(VerticalAlignment::Center),
                            ),
                        body_text(app, &app.status)
                            .foreground(color)
                            .margin(Thickness::new(
                                0.0,
                                -TEXT_OPTICAL_OFFSET,
                                0.0,
                                TEXT_OPTICAL_OFFSET,
                            ))
                            .grid_column(1)
                            .max_width(text_width)
                            .automation_id("notice.text")
                            .automation_name(&app.status)
                            .vertical_alignment(VerticalAlignment::Center),
                        action,
                        icon_button(app, Symbol::Cancel, "notice.dismiss", "关闭通知")
                            .min_height(TOOL_BUTTON_SIZE)
                            .height(TOOL_BUTTON_SIZE)
                            .width(TOOL_BUTTON_SIZE)
                            .padding(SPACE_8 - STROKE_WIDTH)
                            .background(surface)
                            .content(icon(Symbol::Cancel, ICON_SIZE).tooltip("关闭通知"))
                            .grid_column(3)
                            .horizontal_alignment(HorizontalAlignment::Right)
                            .on_click(
                                context.callback(move |()| Message::DismissNotice(status.clone())),
                            ),
                    )),
            ),))
        .into()
}

fn empty(app: &Manager, context: &ViewContext<Manager>) -> View {
    if app
        .current()
        .is_some_and(|item| item.connection == Connection::Attached)
    {
        return Grid::new().into();
    }
    let (title, description, action) = match app.current() {
        None => (
            "添加一个窗口位",
            "为已打开的微信安排一个独立位置。",
            "新建窗口位",
        ),
        Some(item) if item.connection == Connection::Disconnected => (
            "微信窗口已断开",
            "原名称已保留，可以重新选择微信窗口。",
            "重新连接",
        ),
        Some(_) => (
            "连接一个微信窗口",
            "选择已打开的微信，或使用准星拖选。",
            "连接微信窗口",
        ),
    };
    let add = app.current().is_none();
    let colors = palette(app);
    let mut actions: Vec<View> = vec![
        accent_button(app, action)
            .height(CONTROL_HEIGHT)
            .padding(Thickness::xy(SPACE_24, 0.0))
            .automation_name(action)
            .automation_id(if add { "content.add" } else { "picker.open" })
            .on_click(context.callback(move |()| {
                if add {
                    Message::Add
                } else {
                    Message::ShowPicker
                }
            }))
            .into(),
    ];
    if !add {
        actions.push(super::picker::crosshair(app, context).into());
    }
    let mut children: Vec<View> = vec![
        StackPanel::new()
            .spacing(SPACE_8)
            .children((
                TextBlock::new()
                    .automation_id("content.title")
                    .text(title)
                    .font_size(FONT_TITLE)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .text_wrapping(TextWrapping::Wrap),
                body_text(
                    app,
                    if app.picking {
                        "拖到微信窗口后松开，按 Esc 取消。"
                    } else {
                        description
                    },
                )
                .foreground(colors.secondary),
            ))
            .into(),
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .horizontal_alignment(HorizontalAlignment::Left)
            .spacing(SPACE_12)
            .children(actions)
            .into(),
    ];
    if let Some(target) = app.selected {
        let available: Vec<_> = app
            .windows
            .iter()
            .filter(|info| app.bound_name(info).is_none())
            .collect();
        let cards = available
            .iter()
            .take(4)
            .map(|info| {
                let candidate = (*info).clone();
                let label = format!(
                    "{} · PID {} · {}",
                    info.title,
                    info.pid,
                    info.executable.display()
                );
                let action_label = format!("嵌入微信窗口：{label}");
                button(app, "")
                    .transitions([])
                    .min_height(CANDIDATE_ROW_HEIGHT)
                    .padding(SPACE_12)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_alignment(VerticalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .vertical_content_alignment(VerticalAlignment::Center)
                    .corner_radius(RADIUS_CARD)
                    .automation_id(format!("desktop.connect.{}", info.pid))
                    .automation_name(&action_label)
                    .content(
                        Grid::new()
                            .children_transitions([])
                            .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                            .children((
                                Border::new()
                                    .width(TOOL_BUTTON_SIZE)
                                    .height(TOOL_BUTTON_SIZE)
                                    .margin(Thickness::new(0.0, 0.0, SPACE_12, 0.0))
                                    .corner_radius(RADIUS_CONTROL)
                                    .background(colors.success_surface)
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .content(
                                        icon(Symbol::Message, ICON_SIZE)
                                            .horizontal_alignment(HorizontalAlignment::Center)
                                            .vertical_alignment(VerticalAlignment::Center),
                                    ),
                                StackPanel::new()
                                    .grid_column(1)
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .children((
                                        TextBlock::new()
                                            .text(&info.title)
                                            .font_size(FONT_NAV)
                                            .font_weight(FontWeight::SEMI_BOLD)
                                            .text_wrapping(TextWrapping::Wrap),
                                        TextBlock::new()
                                            .text(format!("PID {}", info.pid))
                                            .font_size(FONT_BADGE)
                                            .foreground(colors.secondary),
                                    )),
                                TextBlock::new()
                                    .grid_column(2)
                                    .text("嵌入")
                                    .font_size(FONT_BADGE)
                                    .foreground(colors.secondary)
                                    .margin(Thickness::new(SPACE_8, 0.0, 0.0, 0.0))
                                    .vertical_alignment(VerticalAlignment::Center),
                            )),
                    )
                    .on_click(
                        context
                            .callback(move |()| Message::ConnectDesktop(target, candidate.clone())),
                    )
                    .tooltip(&label)
            })
            .collect::<Vec<View>>();
        let mut detected: Vec<View> = vec![
            Grid::new()
                .columns([GridLength::STAR, GridLength::Auto, GridLength::Auto])
                .children((
                    body_text(app, "桌面运行中的微信")
                        .font_size(FONT_NAV)
                        .vertical_alignment(VerticalAlignment::Center),
                    TextBlock::new()
                        .grid_column(1)
                        .text(format!("{} 个", available.len()))
                        .font_size(FONT_BADGE)
                        .automation_id("desktop.count")
                        .foreground(colors.secondary)
                        .vertical_alignment(VerticalAlignment::Center),
                    icon_button(app, Symbol::Refresh, "desktop.refresh", "刷新桌面微信")
                        .grid_column(2)
                        .margin(Thickness::new(SPACE_8, 0.0, 0.0, 0.0))
                        // Background polling must not interrupt the resting or hover visual state.
                        .is_enabled(!app.picking)
                        .on_click(context.callback(|()| Message::RefreshWindows)),
                ))
                .into(),
        ];
        if cards.is_empty() {
            detected.push(
                body_text(
                    app,
                    if app.scanning {
                        "正在查找微信窗口…"
                    } else {
                        "未发现可连接窗口，请先打开微信。"
                    },
                )
                .font_size(FONT_CAPTION)
                .foreground(colors.secondary)
                .into(),
            );
        } else {
            detected.push(StackPanel::new().spacing(SPACE_8).children(cards).into());
            if available.len() > 4 {
                detected.push(
                    button(app, "查看全部窗口…")
                        .style(ButtonStyle::TextLink)
                        .automation_id("desktop.all")
                        .on_click(context.callback(|()| Message::ShowPicker))
                        .into(),
                );
            }
        }
        children.push(
            Border::new()
                .border_brush(colors.separator)
                .border_thickness(Thickness::new(0.0, STROKE_WIDTH, 0.0, 0.0))
                .padding(Thickness::new(0.0, SPACE_16, 0.0, 0.0))
                .content(StackPanel::new().spacing(SPACE_8).children(detected))
                .into(),
        );
    }
    ScrollViewer::new()
        .content(
            Grid::new()
                .margin(SPACE_32)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .children((StackPanel::new()
                    .automation_id("content.form")
                    .automation_name("连接工作区")
                    .spacing(SPACE_24)
                    .children(children),)),
        )
        .into()
}

fn popup_panel(popup: Popup, app: &Manager, context: &ViewContext<Manager>) -> View {
    let colors = palette(app);
    let content: View = match popup {
        Popup::Launch => {
            let count = launch_count(app.launch_amount).ok();
            StackPanel::new()
                .spacing(SPACE_12)
                .margin(SPACE_8)
                .children((
                    TextBlock::new()
                        .text("本次启动数量")
                        .font_weight(FontWeight::SEMI_BOLD),
                    Border::new()
                        .automation_id("launch.count")
                        .min_height(CONTROL_HEIGHT)
                        .automation_name("本次启动数量，1 至 9")
                        .content(
                            NumberBox::new()
                                .vertical_alignment(VerticalAlignment::Center)
                                .minimum(1.0)
                                .maximum(9.0)
                                .small_change(1.0)
                                .value(app.launch_amount)
                                .spin_button_placement_mode(
                                    NumberBoxSpinButtonPlacementMode::Inline,
                                )
                                .on_value_changed(context.callback(Message::LaunchCount)),
                        ),
                    TextBlock::new()
                        .text("仅用于本次，不更改默认数量。")
                        .font_size(FONT_CAPTION)
                        .text_wrapping(TextWrapping::Wrap)
                        .opacity(0.7),
                    accent_button(app, "启动微信")
                        .element_ref(&app.popup_focus)
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .automation_name("启动微信")
                        .automation_id("launch.once")
                        .is_enabled(count.is_some())
                        .on_click(context.callback(move |()| Message::Launch(count))),
                ))
                .into()
        }
    };

    Grid::new()
        .element_ref(&app.popup_view)
        .automation_id("popup.panel")
        .automation_name("操作菜单")
        .width(FIELD_WIDTH)
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Bottom)
        .margin(Thickness::new(SPACE_12, 0.0, 0.0, launch_popup_bottom(app)))
        .children((Border::new()
            .opacity(app.popup_opacity)
            .background(colors.surface)
            .border_brush(colors.separator)
            .border_thickness(STROKE_WIDTH)
            .corner_radius(RADIUS_PANEL)
            .padding(SPACE_8)
            .content(content),))
        .into()
}

fn sidebar_actions_height(app: &Manager) -> f64 {
    if app.sidebar_compact() {
        CONTROL_HEIGHT * 2.0 + SPACE_8
    } else {
        CONTROL_HEIGHT
    }
}

fn launch_popup_bottom(app: &Manager) -> f64 {
    (app.navigation_footer_height + sidebar_actions_height(app)) / 2.0 + SPACE_8
}

pub(crate) fn popup_position(_popup: Popup, app: &Manager) -> (f64, f64, f64) {
    (
        SPACE_12,
        TITLE_HEIGHT + app.viewport_size.1 - launch_popup_bottom(app) - app.popup_height,
        FIELD_WIDTH,
    )
}

fn dialog(app: &Manager, context: &ViewContext<Manager>) -> ContentDialog {
    let active = app.dialog;
    let mut items: Vec<View> = Vec::new();
    let mut actions: Vec<View> = vec![
        button(
            app,
            if matches!(active, Some(Dialog::Unsaved { .. })) {
                "继续编辑"
            } else {
                "取消"
            },
        )
        .width(DIALOG_ACTION_WIDTH)
        .automation_id("CloseButton")
        .on_click(context.callback(move |()| Message::CloseDialog(active)))
        .into(),
    ];
    let title = match active {
        Some(Dialog::Rename(_)) => {
            items.push(body_text(app, "名称（1～40 个字符）").into());
            items.push(
                TextBox::new()
                    .automation_id("container.name")
                    .automation_name("名称（1～40 个字符）")
                    .min_height(CONTROL_HEIGHT)
                    .corner_radius(RADIUS_CONTROL)
                    .background(palette(app).control)
                    .border_brush(palette(app).strong_separator)
                    .text(&app.rename)
                    .on_text_changed(
                        context
                            .callback(|text: std::rc::Rc<str>| Message::Rename(text.to_string())),
                    )
                    .into(),
            );
            actions.push(
                accent_button(app, "保存")
                    .width(DIALOG_ACTION_WIDTH)
                    .automation_name("保存名称")
                    .automation_id("container.save")
                    .on_click(context.callback(|()| Message::CommitRename))
                    .into(),
            );
            "重命名窗口位"
        }
        Some(Dialog::Remove(_)) => {
            items.push(body_text(app, "微信将返回桌面，窗口位会被移除。微信继续运行。").into());
            actions.push(
                button(app, "")
                    .content(button_text("移除").foreground(ThemeBrush::SystemCritical))
                    .width(DIALOG_ACTION_WIDTH)
                    .automation_id("container.confirm-remove")
                    .on_click(context.callback(|()| Message::ConfirmRemove))
                    .into(),
            );
            "移除窗口位？"
        }
        Some(Dialog::Unsaved { closing }) => {
            items.push(body_text(app, "设置尚未保存，是否保存这些修改？").into());
            actions.push(
                button(app, "放弃修改")
                    .width(DIALOG_ACTION_WIDTH)
                    .automation_id("draft.discard")
                    .on_click(context.callback(|()| Message::DiscardAndLeave))
                    .into(),
            );
            actions.push(
                accent_button(
                    app,
                    if closing {
                        "保存并关闭"
                    } else {
                        "保存并返回"
                    },
                )
                .width(DIALOG_ACTION_WIDTH)
                .automation_id("draft.save-leave")
                .on_click(context.callback(|()| Message::SaveAndLeave))
                .into(),
            );
            "有未保存的修改"
        }
        None => "",
    };
    if !app.dialog_error.is_empty() {
        items.push(
            body_text(app, &app.dialog_error)
                .automation_id("dialog.error")
                .foreground(ThemeBrush::SystemCritical)
                .into(),
        );
    }
    items.push(
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(SPACE_8)
            .margin(Thickness::new(0.0, SPACE_8, 0.0, 0.0))
            .horizontal_alignment(HorizontalAlignment::Right)
            .children(actions)
            .into(),
    );
    ContentDialog::new()
        .is_open(active.is_some())
        .title(title)
        .content(
            StackPanel::new()
                .spacing(SPACE_16)
                .min_width(DIALOG_MIN_WIDTH)
                .max_width(DIALOG_MAX_WIDTH)
                .children(items),
        )
        .on_closed(context.callback(move |_: ContentDialogResult| Message::CloseDialog(active)))
}
