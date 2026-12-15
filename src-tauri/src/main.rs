#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "五行智能选股 v{}\n\n用法:\n  wuxing-stock-picker.exe                 启动桌面图形终端\n  wuxing-stock-picker.exe --minimized     最小化到系统托盘启动\n  wuxing-stock-picker.exe --daily-run     无界面执行今日板块/情绪/选股闭环\n    --only <all|boards|pattern|factor>    指定执行模块（默认 all）\n    --export-excel                        同时导出 8 页签 板块每日记录.xlsx\n  wuxing-stock-picker.exe --version       输出版本号",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("wuxing-stock-picker {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if args.iter().any(|a| a == "--daily-run") {
        let mut only = "all".to_string();
        if let Some(pos) = args.iter().position(|a| a == "--only") {
            if let Some(v) = args.get(pos + 1) {
                only = v.clone();
            }
        }
        let export_excel = args.iter().any(|a| a == "--export-excel");
        if let Err(e) = wuxing_stock_picker_lib::run_cli_daily(&only, export_excel) {
            eprintln!("CLI 执行失败: {}", e);
            std::process::exit(1);
        }
        return;
    }

    wuxing_stock_picker_lib::run()
}
