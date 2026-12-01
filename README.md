# rsCode

Windows x64 原生代码编辑器。编辑、查找和工作台模块从 Microsoft Code - OSS 1.148.0 的固定提交移植。界面使用 Win32、Direct2D 和 DirectWrite，文档使用带 UTF-16 行列索引的 Piece Tree。资源管理器、搜索和格式化均在本机运行。此版本已排除 AI、账号登录和云同步功能。

## 启动

便携包解压后运行 `rscode.exe`。将同包的 `rg.exe` 保存在可执行文件旁，用于项目搜索。Rust 格式化使用已安装的 `rustfmt`，JSON 格式化随程序提供。

```powershell
.\rscode.exe
.\rscode.exe C:\projects\example
.\rscode.exe C:\projects\example C:\projects\example\src\main.rs
```

| 操作 | Windows 快捷键 |
| --- | --- |
| 新建、打开、保存、另存为 | Ctrl+N、Ctrl+O、Ctrl+S、Ctrl+Shift+S |
| 全部保存 | Ctrl+K 后按 S |
| 文档查找、替换 | Ctrl+F、Ctrl+H |
| 下一个、上一个匹配 | F3、Shift+F3 |
| 项目查找、替换 | Ctrl+Shift+F、Ctrl+Shift+H |
| 命令面板、格式化当前 Rust 或 JSON 文档 | Ctrl+Shift+P、Shift+Alt+F |
| 保留预览标签 | 双击标签或资源管理器中的文件，或 Ctrl+K 后按 Enter |
| 固定／取消固定标签 | Ctrl+K 后按 Shift+Enter，或使用标签右键菜单 |
| 左右移动当前标签 | Ctrl+Shift+PageUp／PageDown |
| 分栏、切换标签、关闭标签 | Ctrl+反斜杠、Ctrl+Tab、Ctrl+W |
| 显示或折叠主侧栏、输出面板 | Ctrl+B、Ctrl+J |
| 添加光标 | Alt+单击、Ctrl+Alt+上／下 |
| 加选下一处匹配、选中所有匹配 | Ctrl+D、Ctrl+Shift+L |
| 矩形选区 | 鼠标中键拖动、Shift+Alt+拖动，或 Ctrl+Shift+Alt+方向键／PageUp／PageDown |
| 跳到配对括号、删除配对括号 | Ctrl+Shift+反斜杠、Ctrl+Alt+Backspace |
| 插入缩进、减少缩进 | Tab、Shift+Tab |
| 切换自动折行 | Alt+Z |
| 折叠、展开 | Ctrl+Shift+[、Ctrl+Shift+] |
| 折叠全部、展开全部 | Ctrl+K 后按 Ctrl+0、Ctrl+K 后按 Ctrl+J |
| 按词移动、扩展选区 | Ctrl+左右方向键、Ctrl+Shift+左右方向键 |
| 向上或向下移动行、复制行 | Alt+上下方向键、Alt+Shift+上下方向键 |
| 删除行、在上方或下方插入行 | Ctrl+Shift+K、Ctrl+Shift+Enter、Ctrl+Enter |
| 行注释、块注释 | Ctrl+/、Shift+Alt+A |

状态栏显示当前文件的缩进方式和宽度。单击该项可选择空格或制表符、单独更改 Tab 的显示宽度、转换现有缩进，或重新检测文件。命令面板中的 `Reindent Lines` 和 `Reindent Selected Lines` 分别调整整个文件和选中行。将 `editor.autoIndentOnPaste` 设为 `true` 后，在 `editor.autoIndent` 为 `full` 时，粘贴内容会按语言规则调整缩进。如果缩进发生调整，第一次撤销会还原原始缩进，第二次会移除粘贴的内容。

输入括号或引号时默认按语言规则自动闭合、覆盖跳过或包围当前选区，退格会联动删除刚自动插入的空配对。可通过 `editor.autoClosingBrackets`、`editor.autoClosingQuotes`、`editor.autoClosingComments`、`editor.autoClosingOvertype`、`editor.autoClosingDelete` 和 `editor.autoSurround` 调整策略，并在设置文件左侧用铅笔菜单修改。开启 `editor.trimWhitespaceOnDelete` 后，在行尾按 Delete 合并下一行时会一并移除下一行前导空白；开启 `editor.stickyTabStops` 后，空白缩进内的光标移动、鼠标点击和 Delete 会按制表位步进。

用 File 菜单打开目录。搜索侧栏的省略号展开包含和排除规则。项目替换显示每处命中及替换文本。已打开的文档在缓冲区中修改，可撤销和保存。关闭的文件在核对磁盘内容后逐文件提交。底部输出显示冲突和工具错误。

关闭窗口会保存工作区布局。再次打开同一目录时，程序会恢复编辑器组、标签顺序、选区、滚动位置、折叠和折行状态。未指定路径时会尝试恢复上次打开的工作区。默认状态目录为 `%LOCALAPPDATA%\rsCode\User`，可通过 `--user-data-dir <目录>` 使用独立配置。`--list-commands` 输出命令面板注册的 ID。

编辑过的文件和未命名草稿会在停止输入约一秒后备份到 `%LOCALAPPDATA%\rsCode\Backups`。异常终止后只能恢复最近一次成功写入的内容。正常关闭最后一个窗口时，程序会先写完待处理的备份。再次启动时会恢复草稿、选区和分栏。恢复后如果原文件已被其他程序修改，可以另存为。

用户设置 `files.hotExit` 默认为 `"onExit"`。设为 `"off"` 后，正常退出时会询问是否保存，同时保留异常退出恢复能力。设为 `"onExitAndWindowClose"` 后，切换文件夹或单独关闭一个文件夹窗口也会保留草稿。显式关闭带有修改的标签时仍会询问是否保存。

按 Shift+Alt+右逐层扩大选区，按 Shift+Alt+左沿原路径缩小。JSON 和 JSONC 支持选择字符串内容、引号、整条属性以及后面的逗号。可用 `editor.smartSelect.selectSubwords` 和 `editor.smartSelect.selectLeadingAndTrailingWhitespace` 调整层级。

按 Ctrl+Shift+句点替换为下一个值，按 Ctrl+Shift+逗号替换为上一个值。选中整个数值时会对它加减一，光标下的单个数字也能单独调整。命令同样支持 `true`／`false` 等上游内置词组。

要移动单行选中的文字，可以从命令面板运行 `Move Selected Text Left` 或 `Move Selected Text Right`，移动后选区会保留。`Transpose Letters` 交换光标两侧的字符。在行尾执行时，它会交换光标前的两个字符。

资源管理器单击文件会打开预览。修改文件后，标签会自动保留。标签支持 Ctrl 单击多选、Shift 单击连续选择、拖动排序和跨组移动，按住 Ctrl 跨组拖动可复制标签。锁定组会把新文件打开到其他可用组。

## 编辑器设置

命令面板中的 `Open User Settings (JSON)` 和 `Open Workspace Settings (JSON)` 分别打开当前用户配置及 `.vscode/settings.json`。支持 JSONC 注释、尾随逗号和 `[rust]` 等语言覆盖。在设置文件左侧点击铅笔可以修改已支持的布尔或枚举选项。

例如，下面的设置只在 Rust 文件中启用折行，并在每个软换行处显示 `↩`。

```jsonc
{
  "[rust]": {
    "editor.wordWrap": "bounded",
    "editor.wordWrapColumn": 100,
    "editor.wordWrapIndicator": true
  }
}
```

比例字体、中日韩混排或 emoji 文档可设置 `"editor.wrappingStrategy": "advanced"`。启用折行后，Rust 在后台调用本机 Microsoft Edge WebView2 Runtime 测量文本，窗口仍由 Direct2D 绘制。重新打开文档时，程序按之前顶端的文本位置恢复滚动，窗口宽度或折行列数可以改变。默认策略 `simple` 使用原生等宽算法。高级折行的运行时缓存位于用户数据目录的 `Cache/advanced-wrap`。选择屏幕阅读器模式时，折行使用高级策略并取消续行缩进。[WebView2 运行时说明](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/evergreen-vs-fixed-version)

`editor.fullwidthCharacterWidth` 设为 `"twoCells"` 时，等宽字体下的全角字符居中占两格。可用 `editor.letterSpacing`、`editor.fontLigatures` 和 `editor.fontVariations` 调整字距、OpenType 特性和可变字体轴。

`editor.wrappingIndent` 支持续行无缩进、沿用缩进、增加一级或两级缩进。`editor.wordBreak` 可设为 `"keepAll"` 调整中日韩文本的断行。简单折行的 `editor.wordWrapBreakBeforeCharacters` 和 `editor.wordWrapBreakAfterCharacters` 可指定断行字符。在简单策略下开启 `editor.wrapOnEscapedLineFeeds` 后，带双引号的文本中的 `\n` 也参与折行。

`editor.folding` 可按语言关闭折叠。JSON 和 JSONC 默认按语法折叠，`editor.foldingStrategy` 设为 `"indentation"` 后改用缩进和区域标记。`editor.foldingMaximumRegions` 默认为 5000，可设为 10 至 65000。开启 `editor.unfoldOnClickAfterEndOfLine` 后，点击折叠行右侧的空白也能展开。重新打开文件时会检查折叠范围的内容校验值。

`editor.showFoldingControls` 控制折叠箭头的可见性。点击行号可选中整个逻辑行，拖动可扩展选区。Shift 单击或中键点击折叠箭头会先处理子区间，Alt 单击会折叠或展开周围区间。

`editor.lineHeight`、`editor.fontSize`、`editor.fontFamily` 和 `editor.fontWeight` 可以按语言设置。`editor.tokenColorCustomizations.textMateRules` 可以给 Rust、JSON 的特定语法范围设置 `fontSize` 和 `lineHeight` 倍数。例如，把 `{"scope":"comment","settings":{"lineHeight":2,"fontStyle":"italic"}}` 加入规则数组，注释所在的行就会以双倍行高显示。命令面板中的 `Increase Editor Font Size`、`Decrease Editor Font Size` 和 `Reset Editor Font Size` 调整当前窗口的编辑器字号。

## 从源码构建

在 Windows 安装 Rust 和 Visual Studio 的 MSVC C++ 构建工具。项目固定 Rust 1.94.1。便携包脚本会校验上游 ripgrep 压缩包的 SHA-256。

```powershell
cargo run --release -- .
cargo test --release --locked
pwsh -File tools/package.ps1
```

[源码映射](docs/PORT.md) 和 [验收记录](docs/VERIFICATION.md) 说明各模块的移植进度和已验证的范围。
