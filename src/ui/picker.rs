use super::*;
use crate::app::{Manager, Message};
use windows_reactor::*;

pub(super) fn view(app: &Manager, context: &ViewContext<Manager>) -> View {
    let target = app
        .container(app.picker_target)
        .map_or("未选择", |item| item.name.as_str());
    let items = app.windows.iter().enumerate().map(|(index, info)| {
        let label = format!(
            "{} · PID {} · {}",
            info.title,
            info.pid,
            info.executable.display()
        );
        let bound = app
            .bound_name(info)
            .map_or_else(String::new, |name| format!("已连接到 {name}"));
        DataItem::new(format!("{}-{index}", info.pid), &label).content(
            Border::new()
                .padding(SPACE_12)
                .automation_id(format!("window.candidate.{}.{index}", info.pid))
                .automation_name(&label)
                .content(
                    StackPanel::new().spacing(SPACE_4).children((
                        body_text(app, &info.title).font_weight(FontWeight::SEMI_BOLD),
                        TextBlock::new()
                            .text(format!("PID {}   {}", info.pid, bound))
                            .font_size(FONT_CAPTION)
                            .foreground(palette(app).subtle),
                        TextBlock::new()
                            .text(info.executable.to_string_lossy())
                            .font_size(FONT_CAPTION)
                            .foreground(palette(app).subtle)
                            .text_wrapping(TextWrapping::NoWrap)
                            .text_trimming(TextTrimming::CharacterEllipsis),
                    )),
                )
                .tooltip(&label),
        )
    });
    let allowed = app
        .candidate
        .and_then(|i| app.windows.get(i))
        .is_some_and(|info| app.bound_name(info).is_none());
    Grid::new()
        .automation_id("picker.form")
        .automation_name("连接选择区")
        .margin(SPACE_32)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .rows([GridLength::Auto, GridLength::STAR, GridLength::Auto])
        .children((
            StackPanel::new()
                .spacing(SPACE_12)
                .margin(Thickness::new(0.0, 0.0, 0.0, SPACE_16))
                .children((
                    TextBlock::new()
                        .text("选择微信窗口")
                        .font_size(FONT_TITLE)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(palette(app).text)
                        .text_wrapping(TextWrapping::Wrap),
                    body_text(
                        app,
                        if app.picking {
                            "拖到微信窗口后松开，按 Esc 取消。"
                        } else {
                            "选择窗口后，点击右下角的“连接”。"
                        },
                    )
                    .foreground(palette(app).secondary),
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .spacing(SPACE_8)
                        .children((
                            button(app, "")
                                .min_height(CONTROL_HEIGHT)
                                .content(icon_label(Symbol::Refresh, "刷新窗口"))
                                .automation_name("刷新窗口")
                                .automation_id("picker.refresh")
                                .is_enabled(!app.scanning && !app.picking)
                                .on_click(context.callback(|()| Message::RefreshWindows)),
                            crosshair(app, context),
                        )),
                    body_text(
                        app,
                        if app.scanning {
                            "正在查找微信窗口…".into()
                        } else if app.windows.is_empty() {
                            "未找到可连接窗口。请先打开微信，或在设置中检查程序路径。".into()
                        } else {
                            format!("{} 个窗口 · 将连接到“{target}”", app.windows.len())
                        },
                    )
                    .automation_id("picker.hint")
                    .foreground(palette(app).secondary),
                )),
            ListView::new()
                .transitions([])
                .grid_row(1)
                .automation_id("picker.windows")
                .selection_mode(ListViewSelectionMode::Single)
                .items(items)
                .is_enabled(!app.scanning && !app.picking)
                .selected_index(app.candidate)
                .on_selection_changed(context.callback(Message::ChooseWindow)),
            StackPanel::new()
                .grid_row(2)
                .orientation(Orientation::Horizontal)
                .spacing(SPACE_8)
                .margin(Thickness::new(0.0, SPACE_16, 0.0, 0.0))
                .horizontal_alignment(HorizontalAlignment::Right)
                .children((
                    button(app, "")
                        .content(button_text("取消"))
                        .min_width(DIALOG_ACTION_WIDTH)
                        .automation_name("取消连接")
                        .automation_id("picker.back")
                        .on_click(context.callback(|()| Message::Back)),
                    accent_button(app, "连接")
                        .min_width(DIALOG_ACTION_WIDTH)
                        .automation_name("连接所选窗口")
                        .automation_id("picker.connect")
                        .is_enabled(allowed && !app.picking)
                        .on_click(context.callback(|()| Message::Bind)),
                )),
        ))
        .into()
}

pub(super) fn crosshair(app: &Manager, context: &ViewContext<Manager>) -> Border {
    let colors = palette(app);
    Border::new()
        .automation_id("picker.crosshair")
        .automation_name("按住并拖到微信窗口；也可使用连接列表")
        .padding(Thickness::xy(SPACE_16, SPACE_4))
        .min_height(CONTROL_HEIGHT)
        .background(if app.picking {
            colors.pressed
        } else if app.crosshair_hovered {
            colors.hover
        } else {
            colors.control
        })
        .border_brush(if app.crosshair_hovered || app.picking {
            colors.strong_separator
        } else {
            colors.separator
        })
        .border_thickness(STROKE_WIDTH)
        .corner_radius(RADIUS_CONTROL)
        .content(label_with_icon(
            Viewbox::new()
                .width(ICON_SIZE)
                .height(ICON_SIZE)
                .stretch(Stretch::Uniform)
                .content(
                    FontIcon::new()
                        .glyph("\u{e81d}")
                        .font_size(ICON_SIZE)
                        .foreground(colors.secondary),
                ),
            "准星拖选",
            ICON_SIZE + SPACE_4,
        ))
        .capture_pointer_on_press(true)
        .on_pointer_entered(context.callback(|_: PointerEventInfo| Message::HoverCrosshair(true)))
        .on_pointer_exited(context.callback(|_: PointerEventInfo| Message::HoverCrosshair(false)))
        .on_pointer_pressed(context.callback(|_: PointerEventInfo| Message::PickStart))
        .on_pointer_released(
            context.callback(|point: PointerEventInfo| {
                Message::PickEnd(point.window_x, point.window_y)
            }),
        )
        .on_pointer_canceled(context.callback(|()| Message::PickCancel))
}
