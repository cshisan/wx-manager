use super::*;
use crate::app::{Manager, Message};
use crate::config::CloseBehavior;

fn description(app: &Manager, text: impl AsRef<str>) -> TextBlock {
    body_text(app, text).foreground(palette(app).subtle)
}

fn section(app: &Manager, title: &str, rows: impl IntoIterator<Item = View>) -> StackPanel {
    let mut children = Vec::<View>::new();
    for (index, row) in rows.into_iter().enumerate() {
        if !children.is_empty() {
            children.push(
                Border::new()
                    .height(STROKE_WIDTH)
                    .background(palette(app).separator)
                    .into(),
            );
        }
        children.push(
            Border::new()
                .automation_id(format!("settings.row.{title}.{index}"))
                .automation_name(format!("{title}第{}项", index + 1))
                .min_height(SETTINGS_ROW_HEIGHT)
                .padding(Thickness::xy(0.0, SPACE_8))
                .content(
                    Border::new()
                        .vertical_alignment(VerticalAlignment::Center)
                        .content(row),
                )
                .into(),
        );
    }
    StackPanel::new().spacing(SPACE_8).children((
        body_text(app, title)
            .automation_id(format!("settings.group.{title}"))
            .margin(Thickness::xy(SPACE_16, 0.0))
            .font_weight(FontWeight::SEMI_BOLD)
            .foreground(palette(app).secondary),
        Border::new()
            .padding(Thickness::xy(SPACE_16 - STROKE_WIDTH, 0.0))
            .corner_radius(RADIUS_CARD)
            .border_brush(palette(app).separator)
            .border_thickness(STROKE_WIDTH)
            .background(palette(app).surface)
            .content(StackPanel::new().children(children)),
    ))
}

fn field(app: &Manager, label: &str, control: impl Into<View>) -> Grid {
    let stacked = app.viewport_size.0 < DESKTOP_COLUMNS_WIDTH;
    Grid::new()
        .columns(if stacked {
            vec![GridLength::STAR]
        } else {
            vec![GridLength::STAR, GridLength::Pixel(FIELD_WIDTH)]
        })
        .rows(if stacked {
            vec![GridLength::Auto, GridLength::Auto]
        } else {
            vec![GridLength::Auto]
        })
        .min_height(CONTROL_HEIGHT)
        .children((
            body_text(app, label)
                .automation_id(format!("settings.label.{label}"))
                .margin(if stacked {
                    Thickness::new(0.0, 0.0, 0.0, SPACE_8)
                } else {
                    Thickness::new(0.0, 0.0, SPACE_16, 0.0)
                })
                .vertical_alignment(VerticalAlignment::Center),
            Border::new()
                .grid_column(i32::from(!stacked))
                .grid_row(i32::from(stacked))
                .content(control),
        ))
}

pub(super) fn view(app: &Manager, context: &ViewContext<Manager>) -> View {
    let width = settings_content_width(app.viewport_size.0);
    let children: Vec<View> = vec![
        ScrollViewer::new()
            .automation_id("settings.scroll")
            .content(
                Grid::new()
                    .margin(SPACE_24)
                    .width(width)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .children((StackPanel::new()
                        .automation_id("settings.form")
                        .automation_name("设置内容")
                        .spacing(SPACE_24)
                        .children([general(app, context), about(app, context)]),)),
            )
            .into(),
        Grid::new()
            .grid_row(1)
            .automation_id("settings.footer")
            .automation_name("设置操作")
            .margin(Thickness::xy(SPACE_24, SPACE_16))
            .width((width - SPACE_16 * 2.0).max(0.0))
            .horizontal_alignment(HorizontalAlignment::Center)
            .columns([GridLength::STAR, GridLength::Auto])
            .children((
                Border::new()
                    .automation_id("settings.dirty-hint")
                    .opacity(if app.dirty() { 1.0 } else { 0.0 })
                    .opacity_transition(if app.appearance.animations {
                        NAV_DURATION
                    } else {
                        Duration::ZERO
                    })
                    .vertical_alignment(VerticalAlignment::Center)
                    .is_hit_test_visible(false)
                    .content(description(
                        app,
                        if app.dirty() {
                            "有未保存的修改"
                        } else {
                            ""
                        },
                    )),
                StackPanel::new()
                    .grid_column(1)
                    .orientation(Orientation::Horizontal)
                    .spacing(SPACE_8)
                    .children((
                        button(app, "撤销修改")
                            .automation_name("撤销修改")
                            .automation_id("settings.cancel")
                            .is_enabled(app.dirty() || !app.settings_error.is_empty())
                            .on_click(context.callback(|()| Message::CancelSettings)),
                        accent_button(app, "保存")
                            .automation_name("保存")
                            .automation_id("settings.save")
                            .is_enabled(app.dirty())
                            .on_click(context.callback(|()| Message::SaveSettings)),
                    )),
            ))
            .into(),
    ];
    Grid::new()
        .rows([GridLength::STAR, GridLength::Auto])
        .children(children)
        .into()
}

fn general(app: &Manager, context: &ViewContext<Manager>) -> View {
    let theme = Grid::new()
        .automation_id("settings.theme")
        .automation_name("主题")
        .height(CONTROL_HEIGHT)
        .columns([GridLength::STAR, GridLength::STAR, GridLength::STAR])
        .children(
            [Theme::System, Theme::Light, Theme::Dark]
                .into_iter()
                .enumerate()
                .map(|(index, theme)| {
                    let label = ["跟随系统", "浅色", "深色"][index];
                    button(app, label)
                        .grid_column(index as i32)
                        .padding(Thickness::xy(SPACE_4, SPACE_4))
                        .margin(Thickness::new(
                            0.0,
                            0.0,
                            if index == 2 { 0.0 } else { SPACE_4 },
                            0.0,
                        ))
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .style(if app.draft.theme == theme {
                            ButtonStyle::Accent
                        } else {
                            ButtonStyle::Default
                        })
                        .automation_id(format!("settings.theme.{index}"))
                        .automation_name(format!(
                            "{label}{}",
                            if app.draft.theme == theme {
                                "，已选中"
                            } else {
                                ""
                            }
                        ))
                        .on_click(context.callback(move |()| Message::DraftTheme(Some(index))))
                        .into()
                })
                .collect::<Vec<View>>(),
        );
    let accent = StackPanel::new()
        .automation_id("settings.accent")
        .automation_name("主题色")
        .orientation(Orientation::Horizontal)
        .spacing(SPACE_16)
        .children(
            Accent::ALL
                .into_iter()
                .enumerate()
                .map(|(index, accent)| {
                    let selected = app.draft.accent == accent;
                    let rgb = theme_colors(false, accent)[6];
                    button(app, "")
                        .width(NAV_ROW_HEIGHT)
                        .height(CONTROL_HEIGHT)
                        .padding(SPACE_8)
                        .background(if selected {
                            palette(app).muted_surface
                        } else {
                            palette(app).surface
                        })
                        .content(
                            Border::new()
                                .width(ICON_SIZE + SPACE_8)
                                .height(ICON_SIZE + SPACE_8)
                                .corner_radius(RADIUS_CARD)
                                .background(if app.appearance.high_contrast {
                                    palette(app).accent
                                } else {
                                    Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
                                        .into()
                                })
                                .content(
                                    TextBlock::new()
                                        .text(if selected { "✓" } else { "" })
                                        .foreground(if app.appearance.high_contrast {
                                            palette(app).on_accent
                                        } else {
                                            Color::rgb(255, 255, 255).into()
                                        })
                                        .horizontal_alignment(HorizontalAlignment::Center)
                                        .vertical_alignment(VerticalAlignment::Center),
                                ),
                        )
                        .automation_id(format!("settings.accent.{index}"))
                        .automation_name(format!(
                            "{}{}",
                            Accent::LABELS[index],
                            if selected { "，已选中" } else { "" }
                        ))
                        .on_click(context.callback(move |()| Message::DraftAccent(Some(index))))
                        .tooltip(Accent::LABELS[index])
                })
                .collect::<Vec<View>>(),
        );
    let close_behavior = ComboBox::new()
        .automation_id("settings.close-behavior")
        .automation_name("点击窗口关闭按钮时")
        .min_height(CONTROL_HEIGHT)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .items_source(["直接关闭应用", "最小化为托盘"])
        .selected_index(Some(usize::from(
            app.draft.close_behavior == CloseBehavior::Tray,
        )))
        .on_selection_changed(context.callback(Message::DraftCloseBehavior));
    let mode = ComboBox::new()
        .automation_id("settings.path-mode")
        .automation_name("微信程序路径")
        .min_height(CONTROL_HEIGHT)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .items_source(["自动发现", "指定路径"])
        .selected_index(Some(usize::from(!app.draft.automatic)))
        .on_selection_changed(context.callback(|index| Message::DraftAutomatic(index != Some(1))));
    let count = Border::new()
        .min_height(CONTROL_HEIGHT)
        .automation_id("settings.count")
        .automation_name("默认启动数量，1 至 9 的整数")
        .content(
            NumberBox::new()
                .element_ref(&app.settings_count)
                .vertical_alignment(VerticalAlignment::Center)
                .minimum(1.0)
                .maximum(9.0)
                .small_change(1.0)
                .value(app.draft.count)
                .spin_button_placement_mode(NumberBoxSpinButtonPlacementMode::Inline)
                .on_value_changed(context.callback(Message::DraftCount)),
        );
    StackPanel::new()
        .spacing(SPACE_24)
        .children((
            section(
                app,
                "外观",
                [
                    field(app, "主题", theme).into(),
                    field(app, "主题色", accent).into(),
                ],
            ),
            StackPanel::new().spacing(SPACE_8).children((
                section(
                    app,
                    "微信启动",
                    [
                        field(app, "程序位置", mode).into(),
                        path_fields(app, context),
                        field(app, "默认启动数量", count).into(),
                    ],
                ),
                description(
                    app,
                    "启动数量为 1～9。可在工作台的启动菜单中临时调整本次数量。",
                )
                .automation_id("settings.launch-help")
                .margin(Thickness::xy(SPACE_16, 0.0)),
            )),
            StackPanel::new().spacing(SPACE_8).children((
                section(
                    app,
                    "窗口行为",
                    [field(app, "点击窗口关闭按钮时", close_behavior).into()],
                ),
                description(
                    app,
                    "最小化为托盘后继续运行，点击托盘图标恢复；右键菜单可退出应用。",
                )
                .automation_id("settings.window-help")
                .margin(Thickness::xy(SPACE_16, 0.0)),
            )),
        ))
        .into()
}

fn about(app: &Manager, context: &ViewContext<Manager>) -> View {
    section(
        app,
        "关于",
        [
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(SPACE_12)
                .children((
                    icon(Symbol::Message, TOOL_BUTTON_SIZE),
                    StackPanel::new()
                        .vertical_alignment(VerticalAlignment::Center)
                        .spacing(SPACE_4)
                        .children((
                            body_text(app, format!("微信管理器  {}", env!("CARGO_PKG_VERSION")))
                                .font_weight(FontWeight::SEMI_BOLD),
                            description(app, "在一个工作台管理多个微信窗口。"),
                        )),
                ))
                .into(),
            StackPanel::new()
                .spacing(SPACE_8)
                .children((
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .spacing(SPACE_24)
                        .children((
                            button(app, "项目主页")
                                .style(ButtonStyle::TextLink)
                                .padding(Thickness::xy(0.0, SPACE_4))
                                .automation_id("about.project")
                                .on_click(context.callback(|()| Message::OpenProject)),
                            button(app, "配置文件夹")
                                .style(ButtonStyle::TextLink)
                                .padding(Thickness::xy(0.0, SPACE_4))
                                .automation_id("about.config")
                                .on_click(context.callback(|()| Message::OpenConfig)),
                            button(app, "诊断日志")
                                .style(ButtonStyle::TextLink)
                                .padding(Thickness::xy(0.0, SPACE_4))
                                .automation_id("about.log")
                                .is_enabled(app.log_exists)
                                .on_click(context.callback(|()| Message::OpenLog)),
                        )),
                    description(app, "配置和日志随软件保存，移动整个文件夹即可保留。"),
                ))
                .into(),
        ],
    )
    .into()
}
fn path_fields(app: &Manager, context: &ViewContext<Manager>) -> View {
    if app.draft.automatic {
        Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .children((
                description(
                    app,
                    if app.discovering {
                        "正在检测微信安装位置…"
                    } else {
                        &app.detected
                    },
                )
                .margin(Thickness::new(0.0, 0.0, SPACE_16, 0.0))
                .text_wrapping(TextWrapping::NoWrap)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .vertical_alignment(VerticalAlignment::Center)
                .tooltip(&app.detected),
                button(app, "重新检测")
                    .grid_column(1)
                    .automation_name("重新检测")
                    .automation_id("settings.discover")
                    .is_enabled(!app.discovering)
                    .on_click(context.callback(|()| Message::Discover)),
            ))
            .into()
    } else {
        StackPanel::new()
            .spacing(SPACE_8)
            .children((
                body_text(app, "微信可执行文件"),
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .children((
                        TextBox::new()
                            .element_ref(&app.settings_path)
                            .automation_id("settings.path")
                            .automation_name("微信可执行文件")
                            .min_height(CONTROL_HEIGHT)
                            .corner_radius(RADIUS_CONTROL)
                            .background(palette(app).control)
                            .border_brush(palette(app).strong_separator)
                            .text(&app.draft.path)
                            .margin(Thickness::new(0.0, 0.0, SPACE_8, 0.0))
                            .on_text_changed(context.callback(|text: std::rc::Rc<str>| {
                                Message::DraftPath(text.to_string())
                            })),
                        button(app, "浏览文件…")
                            .grid_column(1)
                            .automation_name("浏览文件")
                            .automation_id("settings.browse")
                            .on_click(context.callback(|()| Message::Browse)),
                    )),
                description(app, "选择微信安装目录中的 Weixin.exe 或 WeChat.exe。"),
            ))
            .into()
    }
}
