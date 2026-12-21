// Documents for the reader's updates (live documents spec §6.2): one of everything it draws, small enough to compare each
// with each.
const long = (n: number) => Array.from({ length: n }, (_, i) => `第 ${i} 段，有些字\n折了行，还有 **粗的** 和 \`code ${i}\`。`).join('\n\n')

export const samples: Record<string, string> = {
  empty: '',
  headings: '# 一\n\n正文。\n\n## 重名\n\n甲\n\n## 重名\n\nSetext\n======\n\n<h2>HTML 的</h2>\n\n> ## 引用里的\n\n## 重名\n',
  prose: '第一段中文，\n折了行。\n\nSecond paragraph,\nfolded.\n\n第三段 **粗**\n接着。\n\n---\n\n> 引用\n> 两行\n',
  lists: '- 一\n- 二\n  - 二点一\n- [x] 做完\n- [ ] 没做\n\n1. 甲\n2. 乙\n\n   乙的第二段\n',
  table: '前面\n\n| 名 | 值 |\n|---|---:|\n| a | 1 |\n| [b](b.md) | 2 |\n\n后面\n',
  code: '看：\n\n```ts\nconst a: number = 1 // <b>\n```\n\n    缩进的代码\n\n`行内` 完\n',
  math: '行内 $a^2$ 和\n\n$$\n\\frac{1}{2}\n$$\n\n之后\n',
  mermaid: '图：\n\n```mermaid\nflowchart LR\n A[开始] --> B[完成]\n```\n\n```mermaid\nnot a diagram\n```\n\n完\n',
  footnotes: '甲[^a]，乙[^b]。\n\n又是甲[^a]。\n\n[^b]: 乙的注，见 [这里][ref]\n[^a]: 甲的注\n\n    第二段\n\n[ref]: x.md "标题"\n\n尾巴\n',
  'footnotes in another order': '乙[^b]。\n\n甲[^a]，乙[^b]。\n\n又是甲[^a]。\n\n[^b]: 乙的注，见 [这里][ref]\n[^a]: 甲的注\n\n    第二段\n\n[ref]: x.md "标题"\n\n尾巴\n',
  links: '见 [甲][a] 和 [乙](b.md)。\n\n没有链接。\n\n![图][p] 与 [外面](../x.md)\n\n[a]: a.md\n[p]: p.png\n',
  'links to elsewhere': '见 [甲][a] 和 [乙](b.md)。\n\n没有链接。\n\n![图][p] 与 [外面](../x.md)\n\n[a]: https://e.test/a\n[p]: https://e.test/p.png\n',
  pictures: '![一](1.png)\n\n字 ![二](图/2.png) 字\n\n![网](https://e.test/x.png)\n\n<img src="3.png" alt="三">\n\n![外](../4.png)\n',
  'pictures, one less': '![一](1.png)\n\n![网](https://e.test/x.png)\n\n![外](../4.png)\n',
  marks: '一段 {==批注的==}{>>为什么？<<} 和 ==亮== ^^也亮^^\n\n单独{>>记一下<<}\n',
  details: '开头\n\n<details>\n<summary>折起来</summary>\n\n里面 **一**\n\n- 里面二\n\n</details>\n\n之后\n',
  frontmatter: '---\ntitle: 甲\ntags: [a]\n---\n# 正文\n\n字\n',
  'frontmatter changed': '---\ntitle: 乙\n---\n# 正文\n\n字\n',
  'an open div': '前\n\n<div align="center">\n\n**居中**\n\n后\n\n## 还在里面\n',
  'open in a paragraph': '前 <b>粗\n\n后面也粗\n\n<p align="center">\n\n<img src="1.png">\n\n中\n\n尾\n',
  'html, closed': '<div>\n\n甲 <span>乙</span>\n\n</div>\n\n<p>丙\n\n丁\n\n</div>\n\n<!-- 注释 <div> -->\n\n戊<br>己\n',
  'more than one batch': '# 长的\n\n' + long(1400) + '\n\n## 尾\n',
}
