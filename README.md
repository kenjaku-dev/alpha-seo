# Alpha SEO

**Alpha SEO** هو تطبيق سطح مكتب مفتوح المصدر (MIT) لتدقيق وفحص مواقع الويب تقنيًا ومحتوائيًا محليًا بالكامل، مبني باستخدام **Tauri v2 + Rust** للواجهة الخلفية و **Svelte 5 + TypeScript + Vite** للواجهة الأمامية.

> **مبادئ التصميم الصارمة:**
> - **محلي وحتمي 100%:** لا يعتمد على أي نموذج ذكاء اصطناعي (LLM/ML) ولا أي واجهة برمجة تطبيقات مدفوعة ولا خدمات سحابية.
> - **مفتوح المصدر بالكامل:** جميع الاعتماديات مرخصة برخص MIT / Apache-2.0 / BSD / ISC.
> - **يعمل بدون اتصال خارجي:** بعد التثبيت لا يتصل بأي خادم خارجي باستثناء صفحات الموقع الذي تفحصه.

---

## الفحوصات العشر المدمجة + محرك الأولويات

| # | الوحدة | أبرز ما تفحصه |
| :--- | :--- | :--- |
| 1 | **Crawler** (`crawler/`) | زحف BFS محدود بالعمق والصفحات، احترام `robots.txt`، بذر `sitemap.xml`، تتبع التحويلات |
| 2 | **Title & Meta** (`checks/title_meta.rs`) | فقدان/قصر/طول/تكرار `<title>` و `<meta name="description">` بحساب الأحرف (Unicode) |
| 3 | **Headings** (`checks/headings.rs`) | فقدان أو تعدد `<h1>`، تخطي المستويات (`H1 -> H3`)، العناوين الفارغة/الطويلة، شجرة العناوين |
| 4 | **Broken Links** (`checks/broken_links.rs`) | فحص متوازٍ (`HEAD` مع fallback إلى `GET`) للروابط الداخلية والخارجية `404/410`، `5xx`، المهلة، سلاسل التحويل |
| 5 | **robots & sitemap** (`checks/robots_sitemap.rs`) | وجود وصحة `robots.txt` وحظر CSS/JS، وصحة XML وعدد روابط `sitemap.xml` |
| 6 | **Structured Data** (`checks/structured_data.rs`) | استخراج JSON-LD، التحقق من الحقول الإلزامية (`Article`, `Product`, `Organization`, `BreadcrumbList`, `FAQPage`) |
| 7 | **Performance** (`checks/performance.rs`) | قياس TTFB وحجم HTML وعدد الطلبات، مع وضع اختياري (`cwv-browser`) لـ LCP/CLS/INP عبر Chromium المحلي |
| 8 | **Content Analysis** (`checks/content_analysis.rs`) | المحتوى الضئيل (`<300`)، بصمة SHA-256 للمحتوى المكرر، حشو الكلمات (`>5%`)، TF ووقت القراءة |
| 9 | **Internal Links** (`checks/internal_links.rs`) | الرسم البياني الموجّه، الصفحات اليتيمة، قليلة الروابط، العميقة (`>4`)، والنهايات المسدودة |
| 10 | **Canonicals & Images** (`checks/canonicals.rs`, `images_alt.rs`) | فقدان/تعارض/تعدد/خارجية `canonical`، وفقدان `alt` والأبعاد والصور الأكبر من `200 KB` |
| + | **Report Engine** (`report/`) | معادلة `priority = severity_weight × impact_weight`، Health Score، أعلى 5 مشكلات، تصدير **HTML / Markdown / JSON** |

---

## متطلبات التشغيل والبناء

- **Rust** (stable toolchain + `cargo`)
- **Node.js 20+** و **pnpm**
- **Linux:** `libwebkit2gtk-4.1`, `libgtk-3`, `librsvg2` (ويُفضَّل `clang` + `mold` أو `lld` لتسريع الربط وتقليل استهلاك الذاكرة)

---

## التشغيل والبناء السريع (Low-RAM / Fast Build)

المشروع مُهيّأ بـ `scripts/fast-cargo.sh` وملفات تعريف منخفضة الذاكرة في `src-tauri/Cargo.toml` (تستخدم `mold`/`lld` تلقائيًا على Linux، وتقلص debuginfo للطرف الثالث، وتحدّ عدد مهام الترجمة على الأجهزة ذات الذاكرة `<= 9 GiB`):

```bash
# تثبيت حزم الواجهة
pnpm install

# تشغيل الاختبارات الشاملة بسرعة وبذاكرة منخفضة
pnpm run test:fast

# تشغيل التطبيق في وضع التطوير
pnpm run dev:fast

# بناء نسخة إنتاج سريعة (الواجهة + الملف التنفيذي المجرد دون تغليف ثقيل)
pnpm run build:fast

# بناء الحزمة الكاملة القابلة للتوزيع (.AppImage / .deb / .dmg / .msi)
./scripts/fast-cargo.sh build-release --bundle
```

### تفعيل قياس Core Web Vitals بمتصفح Chromium المحلي (اختياري)

ميزة `chromiumoxide` اختيارية (`cwv-browser`) لكي يبقى البناء الافتراضي خفيفًا وسريعًا:

```bash
cargo build --manifest-path "src-tauri/Cargo.toml" --features cwv-browser
```

---

## الرخصة

مرخّص بموجب رخصة [MIT](LICENSE).
