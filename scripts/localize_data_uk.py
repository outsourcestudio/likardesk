"""Translate stored UI display strings in JSON metadata files into natural medical Ukrainian.

Re-embeds only the 8 synthetic ward cases (in Ukrainian) via local Ollama (<1s);
all 454 guideline vectors, 426 image vectors, and 399 single-cell vectors remain unchanged.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
from embed_client import BIOMED_MODEL, OllamaEmbedder

CASES_UK = [
    {
        "case_id": "KYIV-BMT-001",
        "title": "ГМЛ FLT3-ITD+, гапло-ТГСК із PTCy, гостра шкірно-кишкова РТПХ III ст. (стероїд-рефрактерна)",
        "tags": ["AML", "FLT3-ITD", "Haplo-HSCT", "PTCy", "SR-aGvHD", "Ruxolitinib"],
        "summary": (
            "Пацієнт 42 роки, діагноз: Гострий мієлоїдний лейкоз із мутацією FLT3-ITD та NPM1, "
            "1-ша повна ремісія (MRD-негативна після 7+3 + мідостаурин і консолідації HiDAC). "
            "Виконано алогенну гаплоїдентичну ТГСК (донор — брат, PBSC), кондиціонування Flu/Bu4, "
            "профілактика РТПХ: посттрансплантаційний циклофосфамід (PTCy Д+3/+4) + такролімус + ММФ. "
            "Приживлення нейтрофілів на Д+17. На Д+34 розвинулася генералізована макулопапульозна висипка >60% BSA "
            "та водяниста діарея 1800 мл/добу (гостра РТПХ III ступеня, підтверджена біопсією шкіри). "
            "Розпочато терапію метилпреднізолоном 2 мг/кг/добу — через 5 днів відповіді немає (стероїд-рефрактерна РТПХ). "
            "Додано руксолітиніб 5 мг × 2 р/добу з ескалацією до 10 мг × 2 р/добу. "
            "Результат: повний регрес шкірних і кишкових проявів до Д+62, підтримувальна профілактика позаконазолом та ацикловіром."
        ),
    },
    {
        "case_id": "KYIV-BMT-002",
        "title": "ГМЛ високого ризику, алло-ТГСК (MUD), інвазивний аспергільоз легень на тлі нейтропенії",
        "tags": ["AML", "MUD-HSCT", "Invasive Aspergillosis", "Voriconazole", "Galactomannan"],
        "summary": (
            "Пацієнтка 54 роки, ГМЛ із комплексним каріотипом і мутацією TP53, після індукції венетоклакс + азацитидин "
            "досягнуто CRi. Проведено алогенну ТГСК від неродинного 10/10 донора, RIC-кондиціонування Flu/Mel + ATG. "
            "На Д+11 на тлі глибокої нейтропенії (ANC <0.1) та фебрильної лихоманки, рефрактерної до меропенему і ванкоміцину, "
            "на КТ ОГК виявлено вогнище у верхній частці правої легені із симптомом гало (halo sign). "
            "Галактоманан у сироватці 2.4, у БАЛ 4.1. Діагноз: імовірний інвазивний легеневий аспергільоз. "
            "Профілактичний флуконазол замінено на внутрішньовенний вориконазол (навантажувальна доза 6 мг/кг × 2, далі 4 мг/кг × 2) "
            "із моніторингом концентрації та корекцією дози такролімусу через інгібування CYP3A4. "
            "Результат: стабілізація та регрес інфільтрату до Д+38 після відновлення нейтрофілів."
        ),
    },
    {
        "case_id": "KYIV-BMT-003",
        "title": "ГЛЛ Ph+, алло-ТГСК, тяжкий синдром синусоїдальної обструкції (VOD/SOS) після Bu/Cy",
        "tags": ["ALL", "Ph+", "VOD/SOS", "Defibrotide", "Busulfan"],
        "summary": (
            "Пацієнт 31 рік, B-лінійний Ph-позитивний гострий лімфобластний лейкоз, ремісія після протоколу з дазатинібом "
            "та інотузумабом озогаміцином (в анамнезі перед ТГСК). Кондиціонування мієлоаблативне Bu/Cy. "
            "На Д+14 зафіксовано швидкий набір маси тіла (+8.5% від вихідної), рефрактерну тромбоцитопенію, "
            "болючу гепатомегалію, асцит за УЗД та зростання загального білірубіну до 68 мкмоль/л (4.0 мг/дл) із ретроградним "
            "кровотоком у ворітній вені. Встановлено діагноз тяжкого VOD/SOS за критеріями EBMT. "
            "Негайно розпочато дефібротид 25 мг/кг/добу в/в (4 введення), суворий контроль водного балансу та діуретики. "
            "Результат: нормалізація білірубіну та розрішення асциту через 21 день терапії."
        ),
    },
    {
        "case_id": "KYIV-BMT-004",
        "title": "МДС високого ризику, зниження донорського химеризму та молекулярний рецидив — превентивна DLI",
        "tags": ["MDS", "Mixed Chimerism", "MRD", "Pre-emptive DLI", "Azacitidine"],
        "summary": (
            "Пацієнт 58 років, МДС із надлишком бластів-2 (MDS-EB2), алло-ТГСК від родинного HLA-ідентичного донора, "
            "RIC Flu/Bu2, профілактика РТПХ CsA + MTX. На Д+120 при плановому контролі кісткового мозку бластів <3%, "
            "однак зафіксовано падіння CD3+ донорського химеризму з 98% до 74% та появу WT1-позитивності (молекулярний рецидив) "
            "без ознак активної РТПХ. Імуносупресію швидко відмінено; проведено 2 курси гіпометилюючої терапії (азацитидин) "
            "та ескалувальні інфузії донорських лімфоцитів (превентивна DLI, старт з 1×10^6 CD3+/кг, далі 5×10^6 CD3+/кг). "
            "Результат: відновлення 100% донорського химеризму, легка контрольована шкірна хРТПХ, ремісія >18 міс."
        ),
    },
    {
        "case_id": "KYIV-BMT-005",
        "title": "Хронічна РТПХ із ураженням легень (облітеруючий бронхіоліт, BOS) та шкіри на Д+280",
        "tags": ["Chronic GvHD", "BOS", "Lung cGvHD", "FAM", "Belumodil", "Ruxolitinib"],
        "summary": (
            "Пацієнтка 47 років, 9 місяців після алло-ТГСК із приводу ГМЛ (PBSC від неродинного донора). "
            "Поступово з'явилися склеродермоподібні вогнища на передпліччях, сухість очей/рота та наростаюча задишка при навантаженні. "
            "За спірометрією: ОФВ1 знизився з 94% до 58%, ОФВ1/ФЖЄЛ 0.61; на КТ ОГК на видиху — «повітряні пастки» (air trapping), "
            "інфекцію виключено за БАЛ. Діагноз: тяжка хронічна РТПХ із синдромом облітеруючого бронхіоліту (BOS). "
            "Призначено схему FAM (інгаляційний флутиказон + азитроміцин + монтелукаст), системні стероїди + руксолітиніб, "
            "при неповній відповіді з боку склеродерми обговорюється белумосудил / ЕКФ (екстракорпоральний фотоферез)."
        ),
    },
    {
        "case_id": "KYIV-BMT-006",
        "title": "Реактивація HHV-6 із лімбічним енцефалітом і затримкою приживлення після пуповинної / гапло-ТГСК",
        "tags": ["HHV-6", "Encephalitis", "Viral Reactivation", "Foscarnet", "Ganciclovir"],
        "summary": (
            "Пацієнт 29 років, гострий Т-лімфобластний лейкоз, гаплоїдентична ТГСК із in vivo Т-клітинною деплецією (ATG). "
            "На Д+24 розвинулася гостра сплутаність свідомості, антероградна амнезія, гіпонатріємія (SIADH) і судомний епізод, "
            "одночасно — вторинна тромбоцитопенія. На МРТ головного мозку: гіперінтенсивний сигнал у медіальних відділах "
            "обох скроневих часток (гіпокамп) на FLAIR/DWI. ПЛР ліквору: ДНК HHV-6B 1.2×10^5 копій/мл (HSV, VZV, EBV, JCV негативні). "
            "Згідно з рекомендаціями ECIL-7 негайно розпочато фоскарнет в/в 90 мг/кг кожні 12 годин (із гідратацією та контролем електролітів). "
            "Результат: кліренс вірусу з ліквору до 14-го дня, значне неврологічне відновлення."
        ),
    },
    {
        "case_id": "KYIV-BMT-007",
        "title": "ХМЛ у хронічній фазі з резистентністю до іматинібу та дазатинібу, мутація T315I",
        "tags": ["CML", "BCR::ABL1", "T315I", "Ponatinib", "Asciminib", "Allo-HSCT"],
        "summary": (
            "Пацієнт 51 рік, хронічний мієлоїдний лейкоз (ХМЛ), ризик ELTS високий. Через 12 міс на іматинібі BCR::ABL1 18% IS, "
            "переведений на дазатиніб — втрата цитогенетичної відповіді через 6 міс. При секвенуванні кіназного домену виявлено "
            "мутацію T315I. Згідно з рекомендаціями ELN 2025 ініційовано асцимініб / понатиніб (з оцінкою серцево-судинного ризику) "
            "та паралельно розпочато пошук HLA-сумісного донора для алло-ТГСК як опції резерву при відсутності глибокої відповіді "
            "або прогресії у бластну фазу."
        ),
    },
    {
        "case_id": "KYIV-BMT-008",
        "title": "Рефрактерна ДВККЛ після 2 ліній терапії — CAR-T терапія (CD19), CRS 2 ст. та ICANS 1 ст.",
        "tags": ["DLBCL", "CAR-T", "CRS", "ICANS", "Tocilizumab", "EBMT/JACIE"],
        "summary": (
            "Пацієнт 49 років, дифузна В-великоклітинна лімфома (DLBCL), ранній рецидив після R-CHOP та R-DHAP. "
            "Проведено лімфодеплецію Flu/Cy та інфузію анти-CD19 CAR-T клітин. На Д+3 лихоманка 39.2°C, гіпотензія, "
            "що потребувала інфузії кристалоїдів, та потреба в низькопотоковому кисні — синдром вивільнення цитокінів (CRS 2 ст.). "
            "Введено тоцилізумаб 8 мг/кг в/в (повторно через 8 год). На Д+6 зниження балу ICE до 7/10 (дисграфія — ICANS 1–2 ст.), "
            "додано дексаметазон 10 мг кожні 6 годин, виключено інфекцію, профілактика судом леветирацетамом. "
            "Результат: повне купірування CRS/ICANS до Д+11, ПЕТ-КТ на Д+30 — повна метаболічна відповідь (Deauville 2)."
        ),
    },
]

IMG_MODALITY_UK = {
    "blood": "Клітини крові (BloodMNIST — мікроскопія)",
    "cxr": "Рентген грудної клітки (PneumoniaMNIST — CXR)",
    "derma": "Дерматологія (DermaMNIST — дерматоскопія)",
}

IMG_LABELS_UK = {
    "blood": {
        0: "Базофіл (Basophil)",
        1: "Еозинофіл (Eosinophil)",
        2: "Еритробласт (Erythroblast)",
        3: "Незрілі гранулоцити (Immature granulocytes)",
        4: "Лімфоцит (Lymphocyte)",
        5: "Моноцит (Monocyte)",
        6: "Нейтрофіл (Neutrophil)",
        7: "Тромбоцит (Platelet)",
    },
    "cxr": {
        0: "Норма (Normal CXR)",
        1: "Пневмонія / інфільтрат (Pneumonia)",
    },
    "derma": {
        0: "Актинічний кератоз / карцинома in situ",
        1: "Базальноклітинна карцинома (BCC)",
        2: "Доброякісний кератоз",
        3: "Дерматофіброма",
        4: "Меланома",
        5: "Меланоцитарний невус",
        6: "Судинне ураження шкіри",
    },
}

SC_LABELS_UK = {
    "B cells": "B-лімфоцити (MS4A1 / CD79A)",
    "CD4 T cells": "CD4+ Т-хелпери (CD3D / IL7R)",
    "CD8 T cells": "CD8+ цитотоксичні Т-клітини (CD8A / CCL5)",
    "NK cells": "NK-клітини (GNLY / NKG7 / KLRD1)",
    "CD14+ Monocytes": "CD14+ класичні моноцити (CD14 / LYZ / S100A8)",
    "FCGR3A+ Monocytes": "FCGR3A+ некласичні моноцити (CD16 / MS4A7)",
    "Dendritic cells": "Дендритні клітини (FCER1A / CST3 / HLA-DQA1)",
    "Megakaryocytes": "Мегакаріоцити / тромбоцити (PPBP / PF4)",
}


def main() -> None:
    # 1. Demo 1 synthetic cases -> Ukrainian + re-embed (8 items, <0.5s)
    gdir = ROOT / "data" / "guidelines"
    (gdir / "cases.json").write_text(json.dumps(CASES_UK, ensure_ascii=False, indent=2), encoding="utf-8")
    embedder = OllamaEmbedder()
    case_texts = [f"title: {c['title']} | text: {c['summary']}" for c in CASES_UK]
    emb_cases = embedder.embed_texts(case_texts, model=BIOMED_MODEL, batch_size=8)
    np.save(gdir / "embeddings_cases.npy", emb_cases)
    print("Updated & re-embedded 8 Ukrainian ward cases.")

    # 2. Demo 2 image metadata & summary
    idir = ROOT / "data" / "images"
    summary = json.loads((idir / "summary.json").read_text(encoding="utf-8"))
    for s in summary:
        k = s["key"]
        s["title_ru"] = IMG_MODALITY_UK[k]
        for c in s["classes"]:
            c["label_ru"] = IMG_LABELS_UK[k][c["id"]]
        mp = idir / f"metadata_{k}.json"
        items = json.loads(mp.read_text(encoding="utf-8"))
        for it in items:
            it["label_ru"] = IMG_LABELS_UK[k][it["label_id"]]
        mp.write_text(json.dumps(items, ensure_ascii=False, indent=2), encoding="utf-8")
    (idir / "summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print("Updated Demo 2 image labels to Ukrainian.")

    # 3. Demo 3 single-cell lineage labels
    sdir = ROOT / "data" / "single_cell"
    panels = json.loads((sdir / "marker_panels.json").read_text(encoding="utf-8"))
    for ct, cfg in panels.items():
        if ct in SC_LABELS_UK:
            cfg["ru"] = SC_LABELS_UK[ct]
    (sdir / "marker_panels.json").write_text(json.dumps(panels, ensure_ascii=False, indent=2), encoding="utf-8")

    cells = json.loads((sdir / "cells_pbmc.json").read_text(encoding="utf-8"))
    for c in cells:
        if c["cell_type"] in SC_LABELS_UK:
            c["cell_type_ru"] = SC_LABELS_UK[c["cell_type"]]
    (sdir / "cells_pbmc.json").write_text(json.dumps(cells, ensure_ascii=False, indent=2), encoding="utf-8")
    print("Updated Demo 3 single-cell lineage labels to Ukrainian.")


if __name__ == "__main__":
    main()
