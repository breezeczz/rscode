# rsCode 源码移植记录

上游固定为 `microsoft/vscode` 的 `1.148.0`，提交为 `661626d0e72f97806550790a98fb87116c9db825`。移植和运行测试使用该提交的源码归档。源码校验清单逐个记录上游相对路径、SHA-256 和对应的本地文件。清单中的一条记录表示该文件包含已移植逻辑，完成情况见下表。[固定提交](https://github.com/microsoft/vscode/commit/661626d0e72f97806550790a98fb87116c9db825) · [源码校验清单](../upstream.lock.json)

| 上游符号 | Rust 入口 | 已移植及核对的行为 |
| --- | --- | --- |
| `Position`、`Range`、`Selection` | `editor::core` | 一基行列、范围端点排序、包含与交集、选区方向。Rust 强类型代替运行时类型判断。 |
| `leftRotate`、`rightRotate`、`fixInsert`、`rbDelete` | `editor::rb_tree::Tree` | 哨兵、红黑着色、父子链接、左子树 UTF-16 长度及换行计数。原对象指针改为可回收的 arena 索引。 |
| `PieceTreeBase`、`PieceTreeTextBufferBuilder` | `editor::piece_tree::PieceTree` | 原文块、追加缓冲区、按长度和换行数下降查找、分裂、插入、删除、CRLF 跨块处理、BOM 和主要换行符判定。ASCII 块紧凑存储，其他块存储 UTF-16。快照共享原文，编辑时对共享追加缓冲区写时复制。 |
| `TextModel`、`SingleModelEditStackElement`、`TextChangeCompressor` | `editor::model::TextModel`、`editor::text_change::compress` | 批量编辑顺序、文本变更事件、版本和替代版本、撤销和重做、输入空格的撤销边界、连续编辑合并。使用创建时的 20 Mi 码元和 30 万行阈值决定大文本着色策略。 |
| `guessIndentation`、`ModelService._setModelOptionsForModel`、`TextModel.detectIndentation` | `editor::indentation`、`editor::model` | 对前一万行统计空格与制表符，处理对齐和候选宽度，区分显示宽度与缩进宽度。模型在打开文件、修改设置和显式重新检测时按各自的规则更新。 |
| `ShiftCommand`、`TabOperation`、`EnterOperation`、`IndentationContextProcessor`、`getReindentEditOperations` | `editor::commands::indentation`、`workbench::indentation` | Tab、反向缩进、换行、转换缩进以及全文和选区重新缩进均通过原生编辑入口执行。Rust 和 JSON 的缩进规则读取 TextMate 的字符串、注释和正则标记。状态栏可按文档切换空格、制表符和显示宽度；同一文档的分栏共享设置。 |
| `AutoIndentOnPaste`、`AutoIndentOnPasteCommand`、`getGoodIndentForLine` | `editor::commands::indentation::paste`、`workbench::clipboard` | 按首行的语言规则确定缩进，并把第二个非空行的宽度差应用到粘贴块的后续行。保留多光标、仅空白和字符串的条件分支。调整缩进与粘贴各有独立的撤销边界。 |
| `DeleteOperations`、`getLeftDeleteOffset`、`AtomicTabMoveOperations` | `editor::commands::delete`、`editor::navigation`、`workbench::edit_pairs` | UTF-16 与 Emoji 组件退格、字素右删、缩进制表位退格、粘性制表位鼠标点击与删除、跨行删除合并前导空白，以及成对字符的自动联动删除与撤销分组。 |
| `AutoClosingOpenCharTypeOperation`、`AutoClosingOvertypeOperation`、`SurroundSelectionOperation`、`CompositionState` | `editor::commands::pairs`、`editor::commands::pairs::composition`、`workbench::edit_pairs` | 按语言配置与语法标记决定引号、括号和注释的自动闭合、跳过覆盖、选区包围、多字符起始配对和未匹配右括号抑制。按编辑器组跟踪自动闭合装饰，分栏各自独立，并支持单字符 IME 组合提交后的闭合、覆盖和包围。 |
| `SearchParams`、`TextModelSearch`、`Searcher`、`ReplacePattern` | `editor::search` | 文档和选区搜索、ECMAScript 正则、UTF-16 捕获范围、零宽匹配推进、多行 LF 搜索与 CRLF 坐标还原、全词和保留大小写。正则执行使用 Rust 的 regress。 |
| `getRgArgs`、`IRgMatch`、工作区结果模型 | `ripgrep`、`workspace_search` | 使用上游版本的 ripgrep 处理磁盘搜索，逐条读取 JSON 事件，将字节列转换为编辑器列。打开的缓冲区参与搜索。替换按文档版本或磁盘内容指纹复核，支持逐项、逐文件和全项目操作。 |
| `formatDocumentWithProvider`、JSON server `onFormat` | `editor::format`、`platform::format_rust` | 异步提供者、版本复核、一次撤销。严格 JSON 的空白编辑与锁定的 JSON 服务进行差分比对。Rust 使用项目 edition 和本机 rustfmt。 |
| `EditorGroupModel`、`GridView`、`SplitView` | `editor::group`、`workbench::grid` | 默认右侧插入标签、最近使用顺序、共享文档、分栏与组内标签、水平及垂直分割、拖动分隔条、关闭空组。 |
| `Layout`、`ActivitybarPart`、`StatusbarPart`、`EditorTabsControl` | `workbench::paint`、`workbench::host` | 按固定版本默认布局的尺寸、间距、面板与标签组织界面。窗口事件由 winit 接收，DirectWrite 负责字形排版和命中测试，Direct2D 绘制。测试从同一次布局和绘制中取得区域边界。 |
| `EditorLayoutInfoComputer`、`MinimapCharRenderer` | `workbench::minimap` | 缩略图宽度公式、字形透明度混合、横向偏移与可见范围。随程序包含上游一倍缩略字形数据。 |

## 本轮直接移植的模块

| 上游源码 | Rust 实现 | 已验证行为 |
| --- | --- | --- |
| `foldingRanges.ts`、`indentRangeProvider.ts`、`syntaxRangeProvider.ts`、`foldingModel.ts`、`hiddenRangeModel.ts` | `editor::folding`、`workbench::folding` | 折叠区间合并、嵌套父节点、数量限制、缩进和语言标记、JSON 语法折叠、折叠层级命令、选区修正。各分栏使用 `contributionsState["editor.contrib.folding"]` 独立保存提供者、行数、折叠区间及导入折叠标志，同时兼容旧版 `folded` 列表。编辑后立即关闭窗口时，从跟踪装饰读取最新行号并计算校验值。 |
| `FoldingController`、`LanguageFeatureDebounceService` | `workbench::folding`、`editor::folding::debounce` | 按语言选择折叠提供者。连续编辑合并重新计算请求，过时任务停止并丢弃结果。按模型与可用提供者记录最近六次耗时。移植区域数上限、行尾空白点击、多个选区锚点展开及导入折叠标志。自动折叠导入需要语言提供者返回 `imports` 区间。 |
| `DOMLineBreaksComputerFactory`、`DomCharWidthReader`、`FontMeasurementsImpl` | `editor::wrapping::advanced`、`workbench::advanced_wrap` | Rust 构造测量用的行、处理 Tab、缩进、全角和注入宽度，按字符矩形的纵坐标二分查找断点。单独的 Windows STA 使用系统 WebView2 提供真实浏览器排版。按批处理并复用相同的连续行，编辑后重测受影响的行，过期结果按请求标识丢弃。 |
| `viewLineRenderer.ts`、`viewLines.css`、`BareFontInfo` | `editor::row_text`、`editor::font`、`workbench::renderer::fonts` | DirectWrite 内联对象预留像素宽度并绘制内嵌文本及双格全角字符。Tab 展开、控制字符表示和 UTF-16 坐标映射用于绘制与鼠标命中。基础字体特性、变化轴和字距参与测量及原生排版。 |
| `monospaceLineBreaksComputer.ts`、`modelLineProjectionData.ts`、`modelLineProjection.ts` | `editor::wrapping`、`editor::view_lines`、`editor::row_text` | 全量断行、利用旧断点重新排版、四档续行缩进、CJK 断词、转义换行和自定义断行字符、UTF-16 坐标与鼠标命中、注入文本坐标、折叠与折行叠加。 |
| `intervalTree.ts`、`TextModel._deltaDecorationsImpl`、`findDecorations.ts` | `editor::interval_tree`、`editor::decoration_store`、`workbench::find_decorations` | 具有 maxEnd 和右子树 delta 的红黑区间树、四种边界黏附规则、按 owner 查询、复用装饰器 ID、普通／概览／注入文本三棵树。查找和替换的匹配高亮使用文档装饰器。 |
| `linesOperations.ts` 及 copy/move/sort 命令 | `editor::commands` | 移动、复制、删除、合并、倒序和排序行，转换大小写及标识符形式，批量编辑和选区跟踪。 |
| `SmartSelectController`、`WordSelectionRangeProvider`、`BracketSelectionRangeProvider`、`getWordAtText` | `editor::smart_select`、`editor::word_helper`、`workbench::smart_select` | 按单词片段、括号、行及文档逐层扩大或缩小。为每个编辑器组和光标记录历史，重叠选区合并后仍可缩小。移动光标或编辑时丢弃过时结果。 |
| `vscode-json-languageservice` 的 `getSelectionRanges`、JSON 解析器，及 `jsonc-parser` 扫描器 | `editor::smart_select::json` | 支持字符串内外、属性、数组成员和逗号范围，包括注释、尾随逗号及不完整输入。原生实现用显式栈处理嵌套，只保留包含查询位置的语法树分支。 |
| `BasicInplaceReplace`、`EditorWorker.$navigateValueSet`、`InPlaceReplaceController`、`InPlaceReplaceCommand` | `editor::value_replace`、`workbench::value_replace` | 移植数字与文本值组的前后替换、原选区计算、撤销边界，以及每组独立的 350 ms 装饰。模型版本或主光标发生变化时忽略过期回复。上游轮廓样式只应用于浅色主题。 |
| `MoveCaretCommand`、`MoveCaretAction`、`TransposeLettersAction`、`CommandExecutor._getLoserCursorMap` | `editor::commands::caret`、`editor::navigation` | 左右移动单行选区、按字素交换光标前后的字符、在行尾交换光标前的两个字符。按上游顺序解决多光标的编辑重叠，恢复选区及撤销／重做。 |
| `cursorWordOperations.ts`、`wordOperations.ts`、`wordPartOperations.ts` | `editor::commands::word` | 按词和词内片段移动、扩选、删除，区分空白与分隔符，使用 Windows ICU 处理指定语言的分词。 |
| `MultiCursorSession`、`CursorCollection.normalize`、`CursorMoveCommands`、`MoveOperations` | `editor::commands::multicursor`、`editor::navigation` | 多光标查找与焦点规则、按词匹配、附加或移动最后一个选区、逻辑行与可见行导航、跨空白行及视口定位。 |
| `LineCommentCommand`、`BlockCommentCommand`、`SelectionAnchorController` | `editor::commands::comment`、`editor::commands::anchor` | 批量注释、缩进对齐、注释边界处选区恢复，以及通过装饰器跟踪选择锚点。 |
| `cursorColumnSelection.ts`、`columnSelectionPasteCommand.ts`、`clipboardUtils.ts` | `editor::column_selection`、`editor::clipboard`、`workbench::columns` | 按可见列建立矩形选区，处理制表符、宽字符和折行，在多光标粘贴时分发文本。Windows 适配层读写列选择元数据，支持从资源管理器粘贴多个文件路径。 |
| `bracketMatching.ts`、`bracketPairsImpl.ts`、`bracketPairsTree/parser.ts` | `editor::brackets`、`workbench::bracket_matching` | 当前三种内置语言的单字符括号查询、跳转、选取、删除与高亮。普通文档用括号节点和父索引，从改动行重建后缀。超过 500 万 UTF-16 单元时切换为大文档方向扫描。上游通用平衡语法树的完整子树复用、多字符括号和嵌入语言仍待移植。 |
| `DecorationsOverviewRuler._render`、`OverviewRulerDecorations.accept` | `editor::overview`、`workbench::overview` | 分组、按层次绘制、标尺分道、最小像素高度、相邻色块合并、光标标记；已接入查找及括号装饰。 |
| `EditorGroupModel.openEditor/doCloseEditor`、`editorGroupView.ts`、`editorCommands.ts`、`multiEditorTabsControl.ts` | `editor::group`、`workbench::tabs`、`workbench::tab_drag` | 管理活动与多选标签、MRU、预览替换、保留、固定、临时状态及关闭事件。支持固定标签保护、组锁定、批量关闭、组内排序、跨组拖动、Ctrl 拖动复制和单行标签滚动。 |
| `GlyphMarginLanesModel`、`GlyphMarginWidgets`、`DedupOverlay`、`FoldingDecorationProvider` | `editor::margin`、`editor::glyph_widgets`、`editor::folding::decoration`、`workbench::margins` | 按行分配左、中、右图标列，处理常驻列、控件竞争、同层图标合并，以及按编辑器组隔离的折叠装饰。行号、折叠箭头、折叠占位符及对应点击区域共用布局坐标。原生图标绘制支持随程序打包的 Codicons。 |
| `WordWrapIndicatorOverlay`、`EditorLayoutInfoComputer`、`CursorMoveCommands.line` | `editor::view_settings`、`editor::margin_selection`、`workbench::projection` | 用实测字宽计算折行列，区分视口、固定和有界折行；在软换行处绘制指示符，支持固定列宽文档横向滚动，以及从行号开始整行选择。 |
| `ConfigurationModel`、`SettingsEditorModel`、`EditPreferenceWidget` | `editor::preferences`、`workbench::preferences` | 从用户和目录工作区读取 JSONC，合并已移植的显示设置与语言覆盖。设置文件的铅笔菜单可以修改这些布尔值或枚举值。 |
| `LineHeightsManager`、`LinesLayout`、`ViewLayout`、`ViewZones`、`ScrollbarState` | `editor::line_heights`、`editor::lines_layout`、`editor::view_zones`、`workbench::vertical` | 按装饰器 ID 批量更新视觉行高度，保留重叠区间的最大值及稀疏前缀和，计算留白、视口和滚动条。绘制、命中、滚动和概览标尺读取同一纵向几何。按标签保存首行和行内像素偏移。 |
| `vscode-textmate` 9.3.2 的 `ThemeTrieElement`、`FontAttribute.with`，以及 Code - OSS `TokenizationFontDecorationProvider`、`BareFontInfo`、`EditorZoom` | `editor::token_theme`、`workbench::token_fonts`、`workbench::renderer` | 支持 Rust／JSON TextMate 作用域的字体继承与主题定制，用 DirectWrite 排版字体族、字号、字重、斜体、下划线和删除线。不同字体片段独立缓存，大文档字体标注在后台按版本发布。 |
| `WorkingCopyBackupService`、`WorkingCopyBackupsModel`、`NativeWorkingCopyBackupTracker` | `backup`、`backup::scheduler`、`workbench::recovery` | 移植工作副本的 URI、哈希、备份头、版本和元数据判定、延迟备份及退出决策。文件夹使用上游目录 ID；Windows 原生层另用文件内容指纹检测冲突，为哈希碰撞和同时打开同一目录的进程分配独立存储。 |
| `UntitledTextEditorInputSerializer`、`TextFileEditorModel`、`fileCommands.ts`、`EditorService.saveAll` | `session`、`platform::Document`、`workbench::save` | 恢复未命名文档身份、原文编码和换行符，以及分栏共享的未保存内容。全部保存、仅保存文件和保存当前组根据组顺序收集并去重；具名文档并发保存，未命名文档逐个选择路径。 |
| `SerializableGrid`、`EditorGroupModel.serialize/deserialize`、`EditorPart.createState` | `editor::layout`、`editor::group`、`session`、`workbench::session_state` | 按模型坐标保存顶端位置和像素偏移，折行计算结束后再恢复滚动，兼容旧版视觉行位置。保存和恢复网格方向与相对尺寸、组 ID、组内标签与最近使用顺序、当前编辑器及各标签的视图状态。通过本机配置目录提交状态文件。 |

## 源文件、语法和图标

Rust 与 JSON 的 TextMate 语法来自该提交的内置扩展。主题使用 2026 Dark 及其继承的词法规则。两个语法由本地 Rust TextMate 引擎执行。Codicons 来自上游锁定的 `@vscode/codicons@0.0.46-51`。随程序只包含已使用的图形路径。语法和图标的许可证随包提供。

项目搜索工具对应 `@vscode/ripgrep@1.17.1` 和 Microsoft 的 ripgrep-prebuilt 发布标签 `v15.0.1`。该包的 Windows 可执行文件自报 `ripgrep 15.0.0 (rev 3a612f88b8)`。JSON 格式化与结构化选区使用 `vscode-json-languageservice@6.0.0-next.4` 和 `jsonc-parser@4.0.0-next.1` 做差分核对。清单另记录了 JSON 选区测试的源码提交和发布包中解析器的 SHA-256。Node、esbuild 和 Mocha 用于开发时执行原版测试。

## 兼容范围

首版的范围是本地 UTF-8 文档、资源管理器、编辑器组、搜索、Rust 与 JSON 格式化、输出面板和命令面板。工作台只注册本地命令。AI、账号、登录与云同步均未集成。

当前登记 227 个不同命令 ID，其中包含 `editor.action.smartSelect.grow` 这个兼容别名。[命令登记对照](commands.json) 来自固定提交的七个入口，共观察到 883 个命令。清单包含内部命令和依赖其他服务的命令；登记信息只说明是否有对应入口。

完整源码等价仍在核对。行编辑和词操作的差分轨迹覆盖文本、实际编辑区间与选区，其他核心命令、自定义语言的完整编辑支持、跨窗口拖动，以及独立的固定标签行仍有缺口。字体片段和逐行高度已经接入原生编辑器，高级折行已用原版 DOM 排版逐行核对。不同机器的字体回退和复杂双向文本的逐像素显示、自定义概览标尺配色和第三方 CSS 装饰效果仍需验证。已验证工作区重开、进程强制终止恢复，以及两个进程编辑同一文件时各自的备份。整个工作区目录被移动后的恢复、跨窗口路由及真实多屏 DPI 切换仍待实现或验证。
