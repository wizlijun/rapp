// Every way of showing Markdown that the reader page has (SF-261228-01): one document to look at on a phone, a Mac and
// Windows (gui/lib/dev/reader_demo.dart opens it; the Windows gate's README names each part). With it a picture beside it
// ([readerSamplePicture], as 图.svg), which the page shows from the document's directory.

/// The sample, section by section: each heading names what it shows.
String get readerSample => '''# 阅读页样例（全部能力）

这份文档用来逐项看阅读页能画的东西。每一节的标题写着要看什么。

## 1. mermaid：流程图

```mermaid
flowchart LR
  A[手机] --> B[阅读页]
  B --> C{电脑?}
  C -->|Mac| D[WKWebView]
  C -->|Windows| E[WebView2]
```

## 2. mermaid：时序图

```mermaid
sequenceDiagram
  participant 人
  participant App
  participant 页
  人->>App: 打开文档
  App->>页: rapp.show
  页-->>人: 画好的图
```

## 3. mermaid：写错的图（下面应当有一句原因和原文）

```mermaid
flowchart LR
  A[没有收尾 --> B
```

## 4. 数学公式

行内：质能方程 \$E = mc^2\$，求和 \$\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}\$。

整段：

\$\$
\\int_0^\\infty e^{-x^2}\\,dx = \\frac{\\sqrt{\\pi}}{2}
\$\$

## 5. 代码高亮

```dart
void main() => print('hello');
```

```dockerfile
FROM ubuntu:22.04
RUN apt-get update && apt-get install -y curl
```

```nginx
server { listen 80; location / { proxy_pass http://127.0.0.1:8080; } }
```

```powershell
Get-ChildItem -Path C:\\Users | Where-Object { \$_.Length -gt 1MB }
```

```protobuf
message Note { string title = 1; repeated string tags = 2; }
```

## 6. 脚注

这句话有一个脚注[^1]，这句还有一个[^说明]。

[^1]: 第一个脚注的内容。
[^说明]: 名字是中文的脚注。

## 7. 高亮和批注

==等号高亮==，^^尖号高亮^^，{==有批注的话==}{>>这是批注<<}，单独的批注{>>只有批注<<}。

## 8. 表格

| 平台 | 网页视图 | 缺了怎么办 |
| :--- | :---: | ---: |
| Mac | WKWebView | — |
| Windows | WebView2 | 退回简单版 |
| Linux | 无 | 简单版 |

格子里有很多字、很多段的表（电脑原来退成一段代码）：

| 名字 | 说明 |
| --- | --- |
| 长格子 | ${List.filled(160, '很长的一段话，').join()} |
| 第二行 | 一<br>二<br>三 |

很多列的表（多于 60 列）：

| ${List.generate(64, (i) => '列${i + 1}').join(' | ')} |
| ${List.filled(64, '---').join(' | ')} |
| ${List.generate(64, (i) => '${i + 1}').join(' | ')} |

## 9. HTML 片段

<details><summary>点开看更多</summary>

折起来的内容。

</details>

按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 复制；H<sub>2</sub>O，x<sup>2</sup>。

<p style="color: #ff9f0a">带颜色的一段 HTML。</p>

## 10. 图片

本地的图（和文档放在一起）：

![本地的图](图.svg)

网上的图（不联网，只给链接）：

![网上的图](https://example.com/picture.png)

没有的图：

![不存在](没有这张.png)

## 11. 链接、任务列表、引用

[一个网址](https://example.com)，[跳到第 4 节](#4-数学公式)。

- [x] 做完的事
- [ ] 没做完的事

> 引用的一段，里面有 **粗体**、*斜体*、~~删除线~~ 和 `行内代码`。
''';

/// The picture the sample shows from its directory (图.svg).
const readerSamplePicture = '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="80" viewBox="0 0 240 80">'
    '<rect width="240" height="80" rx="8" fill="#2a6fdb"/>'
    '<text x="120" y="48" font-size="22" text-anchor="middle" fill="#fff" font-family="sans-serif">local picture</text></svg>';
