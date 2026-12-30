# LikarDesk

[English](README.md) · [Українська](README.uk.md) · [Français](README.fr.md) · [Español](README.es.md) · [Português](README.pt.md) · **简体中文**

一款面向医生的免费桌面参考应用。选择您的专科并提出问题，应用会在临床指南中找到答案，并显示附有来源的原文引用。无广告、无需注册、没有付费功能。

- **保护隐私。** 搜索和 AI 均在本地运行，患者数据绝不会离开您的电脑。
- **可核查。** 每条搜索结果都是原文引用，并附有来源、年份和许可证。
- **可离线使用。** 下载好模型和指南后，无需联网。
- **支持您自己的文档。** 可在现成的指南集之外添加 PDF、TXT 或 MD 文件。
- **支持追问。** 输入“儿童呢？”，应用会显示它所理解的完整问题，然后重新检索。对话绝不会保存到磁盘。
- **22 种界面语言**，您可以用自己的语言提问。AI 使用界面语言回答，而不是提问所用的语言；可在右上角切换界面语言。
- **一键更新。** 应用每天向 GitHub 查询一次是否有新版本和新文章。绝不会发送问题、文档或患者数据，也可以关闭此检查。

> **本软件不是医疗器械。** LikarDesk 仅是参考工具，不作诊断、不开处方，也不计算药物剂量。所有决定均由医生作出，并应与原始文献核对。

## 药物剂量

本地运行的小型 AI 模型可能会以令人信服的口吻给出错误的数字，因此它绝不作为剂量的来源。对于剂量问题，应用只显示原文引用。如果模型在其他回答中写出剂量，应用会将其隐藏，并引导您查看引用。该过滤器依靠识别文本模式工作，可能会漏掉不常见的写法，因此请务必以现行的官方药品说明书核对剂量。

## 指南集

| 指南集 | 应用中的名称 | 文章数 |
|---|---|---|
| 血液肿瘤与造血干细胞移植 | Hematology-Oncology & HSCT | 31 |
| 儿科姑息治疗与临床营养 | Pediatric Palliative Care & Clinical Nutrition | 31 |
| 内分泌与糖尿病 | Endocrinology & Diabetology | 30 |
| 儿科药物治疗 | Pediatric Pharmacotherapy | 32 |
| 心血管内科 | Cardiology | 30 |
| 全科医学 | Family Medicine | 30 |
| 妇产科 | Obstetrics & Gynecology | 30 |
| 眼科 | Ophthalmology | 30 |
| 耳鼻咽喉科 | Otolaryngology (ENT) | 30 |
| 感染性疾病 | Infectious Diseases | 30 |
| 皮肤科 | Dermatology | 30 |
| 风湿免疫科 | Rheumatology | 30 |
| 肾内科 | Nephrology | 31 |
| 泌尿外科 | Urology | 28 |
| 神经内科 | Neurology | 29 |
| 精神科 | Psychiatry | 31 |
| 消化与肝病科 | Gastroenterology & Hepatology | 30 |
| 呼吸内科 | Pulmonology | 32 |
| 口腔科 | Dentistry | 30 |
| 麻醉科 | Anesthesiology | 30 |
| 骨科与创伤 | Orthopedics & Traumatology | 31 |
| 急诊与重症医学 | Emergency & Intensive Care | 32 |
| 普通外科 | General Surgery | 29 |
| 儿科 | Pediatrics | 31 |
| 肿瘤科 | Oncology | 33 |

本仓库只包含文章列表。应用会从 NCBI / Europe PMC 将每篇文章下载到您的电脑，并遵循该文章自身的知识共享（Creative Commons）许可证。这些指南集由一名程序员从公开发表的文献中挑选，**尚未经过医生审核**。如果您可以审核其中一套，请[联系我们](mailto:stetris@gmail.com)。

## 安装

请在 [Releases](https://github.com/outsourcestudio/likardesk/releases) 页面下载 macOS（Apple 芯片）、Windows 或 Linux 安装包。

macOS 版本已由 Apple 签名并公证。

| | 最低要求 | 使用 AI 回答 |
|---|---|---|
| 内存 | 8 GB | 16 GB |
| 磁盘 | 2 GB | 10 GB |

Windows 和 Linux 安装包已包含本地 AI 引擎（[Ollama](https://github.com/ollama/ollama)）；在 Mac 上，应用会在首次启动时下载。应用在启动引擎前会校验其 SHA-256。随后会提示下载两个 Google 模型：`embeddinggemma-biomed`（搜索，约 1.4 GB）和 `medgemma2`（回答，约 7.5 GB）。

### Windows：为什么会出现警告，该怎么做

打开文件时，Windows 会显示蓝色窗口“Windows 已保护你的电脑”。凡是 Windows 尚不认识发布者的新程序都会出现此窗口，并不表示发现了病毒。LikarDesk 目前还没有付费的签名证书。

1. 只从 [Releases](https://github.com/outsourcestudio/likardesk/releases) 页面下载 `.exe` 文件。如果浏览器提示该文件不常下载，请选择保留。
2. 打开文件，在蓝色窗口中点击**更多信息**（More info）。
3. 点击下方出现的**仍要运行**（Run anyway）。

<img src="desktop/windows/warning-1-more-info.png" width="360" alt="带有 More info 链接的 Windows 蓝色窗口"> <img src="desktop/windows/warning-2-run-anyway.png" width="360" alt="同一窗口，显示 Run anyway 按钮">

程序只为您本人安装，因此 Windows 不会要求输入管理员密码。医院电脑上的新程序可能被信息科阻止：请联系他们安装。

## 支持本项目

LikarDesk 现在免费，将来也会一直免费。捐款用于开发以及医生审核：**[如何捐款](DONATE.zh-CN.md)**。

不捐款也可以帮忙：审核一套指南、改进翻译，或在 Windows 或 Linux 上测试应用。详见 [CONTRIBUTING.md](CONTRIBUTING.md)（英文）。

## 联系方式

如有疑问，或发现医学内容错误、程序故障，请发送邮件至 **[stetris@gmail.com](mailto:stetris@gmail.com)** 或[提交反馈](https://github.com/outsourcestudio/likardesk/issues/new/choose)。请勿附上任何患者数据。

## 从源代码构建

需要 [Rust](https://rustup.rs)、Node.js 22 以及 [Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/)。

```bash
cd desktop
npm install
npm run tauri dev
```

测试：`cd desktop/src-tauri && cargo test`

## 用途

LikarDesk 面向医疗和医学教育，旨在帮助医生更快地查找和核对证据。作者反对将其用于伤害他人。这是作者的立场，并非许可证的附加条件。

## 许可证

LikarDesk 由 [Sergiy Kurash](https://www.linkedin.com/in/sergiy-k-38a8a237/) 开发。代码采用 [Apache License 2.0](LICENSE)：只要保留许可证和版权声明，您就可以使用、修改和分发，包括用于商业用途。

其他部分适用各自的条款（详见 [NOTICE](NOTICE)）：

- **LikarDesk 名称和徽标**不在代码许可证的授权范围内。修改后的版本必须使用其他名称和图标，详见[名称使用规则](TRADEMARK.md)（英文）。
- **Google 模型**未包含在内，适用 [Health AI Developer Foundations 条款](https://developers.google.com/health-ai-developer-foundations/terms)。
- **文章**适用各自的知识共享许可证。部分许可证（NC）禁止商业使用，部分（ND）禁止分发修改后的版本。
- **Ollama** 采用 MIT 许可证。
