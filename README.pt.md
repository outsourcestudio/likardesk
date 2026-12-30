# LikarDesk

[English](README.md) · [Українська](README.uk.md) · [Français](README.fr.md) · [Español](README.es.md) · **Português** · [简体中文](README.zh-CN.md)

Aplicativo de consulta gratuito para médicos, para computador. Escolha sua especialidade e faça uma pergunta: o aplicativo encontra a resposta em diretrizes clínicas e mostra uma citação literal com a fonte. Sem anúncios, sem cadastro e sem recursos pagos.

- **Privado.** A busca e a IA funcionam localmente. Os dados dos pacientes nunca saem do computador.
- **Verificável.** Cada resultado da busca é uma citação literal com fonte, ano e licença.
- **Funciona offline** depois que os modelos e as diretrizes são baixados.
- **Seus documentos também.** Adicione arquivos PDF, TXT ou MD ao lado dos conjuntos já prontos.
- **Perguntas de acompanhamento.** Pergunte "e em crianças?": o aplicativo mostra a pergunta completa que entendeu e busca novamente. A conversa nunca é salva no disco.
- **Interface em 22 idiomas**, e você pode perguntar no seu próprio idioma. A IA responde no idioma da interface, não no da pergunta: mude-o no canto superior direito.
- **Atualizações com um clique.** Uma vez por dia o aplicativo consulta no GitHub se há novas versões e artigos. Perguntas, documentos e dados de pacientes nunca são enviados, e a verificação pode ser desativada.

> **Não é um dispositivo médico.** O LikarDesk é uma ferramenta de consulta. Ele não faz diagnósticos, não prescreve e não calcula doses de medicamentos. O médico toma cada decisão e a confere na fonte.

## Doses de medicamentos

Um modelo de IA local e pequeno pode apresentar um número errado de forma convincente, por isso ele nunca é a fonte de uma dose. Perguntas sobre doses são respondidas apenas com citações literais. Se o modelo escrever uma dose em outra resposta, o aplicativo a oculta e remete às citações. Esse filtro reconhece padrões de texto e pode deixar passar uma redação incomum, portanto confira sempre a dose na bula oficial em vigor.

## Conjuntos de diretrizes

| Conjunto | Nome no aplicativo | Artigos |
|---|---|---|
| Onco-hematologia e TCTH | Hematology-Oncology & HSCT | 31 |
| Cuidados paliativos pediátricos e nutrição clínica | Pediatric Palliative Care & Clinical Nutrition | 31 |
| Endocrinologia e diabetologia | Endocrinology & Diabetology | 30 |
| Farmacoterapia pediátrica | Pediatric Pharmacotherapy | 32 |
| Cardiologia | Cardiology | 30 |
| Medicina de família | Family Medicine | 30 |
| Obstetrícia e ginecologia | Obstetrics & Gynecology | 30 |
| Oftalmologia | Ophthalmology | 30 |
| Otorrinolaringologia | Otolaryngology (ENT) | 30 |
| Doenças infecciosas | Infectious Diseases | 30 |
| Dermatologia | Dermatology | 30 |
| Reumatologia | Rheumatology | 30 |
| Nefrologia | Nephrology | 31 |
| Urologia | Urology | 28 |
| Neurologia | Neurology | 29 |
| Psiquiatria | Psychiatry | 31 |
| Gastroenterologia e hepatologia | Gastroenterology & Hepatology | 30 |
| Pneumologia | Pulmonology | 32 |
| Odontologia | Dentistry | 30 |
| Anestesiologia | Anesthesiology | 30 |
| Ortopedia e traumatologia | Orthopedics & Traumatology | 31 |
| Emergência e terapia intensiva | Emergency & Intensive Care | 32 |
| Cirurgia geral | General Surgery | 29 |
| Pediatria | Pediatrics | 31 |
| Oncologia | Oncology | 33 |

O repositório contém apenas a lista de artigos. O aplicativo baixa cada texto do NCBI / Europe PMC para o seu computador, sob a licença Creative Commons do próprio artigo. Os conjuntos foram selecionados por um programador a partir de publicações abertas e **ainda não foram revisados por um médico**. Se você puder revisar um deles, [escreva para nós](mailto:stetris@gmail.com).

## Instalação

Baixe o instalador para macOS (Apple Silicon), Windows ou Linux na página [Releases](https://github.com/outsourcestudio/likardesk/releases).

A versão para macOS é assinada e notarizada pela Apple.

| | Mínimo | Para respostas da IA |
|---|---|---|
| Memória | 8 GB | 16 GB |
| Disco | 2 GB | 10 GB |

O motor de IA local ([Ollama](https://github.com/ollama/ollama)) já vem nos instaladores para Windows e Linux; no Mac, o aplicativo o baixa na primeira execução. O aplicativo verifica o SHA-256 antes de iniciá-lo e, em seguida, oferece o download de dois modelos do Google: `embeddinggemma-biomed` (busca, ~1,4 GB) e `medgemma2` (respostas, ~7,5 GB).

### Windows: por que aparece um aviso e o que fazer

Ao abrir o arquivo, o Windows mostra uma janela azul, "O Windows protegeu o computador". Ela aparece para todo programa novo cujo fornecedor o Windows ainda não conhece. Não significa que um vírus foi encontrado. O LikarDesk ainda não tem um certificado de assinatura pago.

1. Baixe o arquivo `.exe` somente na página [Releases](https://github.com/outsourcestudio/likardesk/releases). Se o navegador disser que o arquivo não é baixado com frequência, escolha mantê-lo.
2. Abra o arquivo. Na janela azul, clique em **Mais informações** (More info).
3. Clique em **Executar assim mesmo** (Run anyway), que aparece embaixo.

<img src="desktop/windows/warning-1-more-info.png" width="360" alt="Janela azul do Windows com o link More info"> <img src="desktop/windows/warning-2-run-anyway.png" width="360" alt="A mesma janela com o botão Run anyway">

O programa é instalado somente para você, por isso o Windows não pede a senha de administrador. Em um computador do hospital, a equipe de TI pode bloquear programas novos: peça a ela que o instale.

## Apoie o projeto

O LikarDesk é gratuito e continuará sendo. As doações pagam o desenvolvimento e a revisão por médicos: **[como doar](DONATE.pt.md)**.

Você também pode ajudar sem dinheiro: revise um conjunto de diretrizes, corrija uma tradução ou teste o aplicativo no Windows ou no Linux. Veja [CONTRIBUTING.md](CONTRIBUTING.md) (em inglês).

## Contato

Perguntas, erros no conteúdo médico, falhas: escreva para **[stetris@gmail.com](mailto:stetris@gmail.com)** ou [abra uma solicitação](https://github.com/outsourcestudio/likardesk/issues/new/choose). Nunca inclua dados de pacientes.

## Compilar a partir do código

Você precisa do [Rust](https://rustup.rs), do Node.js 22 e das [dependências de sistema do Tauri](https://v2.tauri.app/start/prerequisites/).

```bash
cd desktop
npm install
npm run tauri dev
```

Testes: `cd desktop/src-tauri && cargo test`

## Finalidade

O LikarDesk foi feito para a medicina e a educação médica: para ajudar os médicos a encontrar e conferir evidências com mais rapidez. O autor é contra o uso do aplicativo para prejudicar pessoas. Essa é a posição do autor, não uma condição adicional da licença.

## Licença

O LikarDesk foi criado por [Sergiy Kurash](https://www.linkedin.com/in/sergiy-k-38a8a237/). O código está sob a [licença Apache 2.0](LICENSE): você pode usar, modificar e distribuir, inclusive comercialmente, desde que mantenha a licença e os avisos de direitos autorais.

As outras partes têm seus próprios termos (detalhes em [NOTICE](NOTICE)):

- **O nome LikarDesk e o logotipo** não são cobertos pela licença do código. Uma versão modificada precisa de outro nome e outro ícone: veja as [regras de uso do nome](TRADEMARK.md) (em inglês).
- **Os modelos do Google** não estão incluídos e seguem os [termos do Health AI Developer Foundations](https://developers.google.com/health-ai-developer-foundations/terms).
- **Os artigos** têm cada um a sua licença Creative Commons. Algumas (NC) proíbem o uso comercial e outras (ND) a distribuição de versões modificadas.
- **O Ollama** está sob a licença MIT.
