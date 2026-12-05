//! Small offline locale catalog shared by all Studio hosts.
use std::{fs,io::{self,Read,Write},path::{Path,PathBuf}};

#[derive(Debug,Default,Clone,Copy,PartialEq,Eq)]
pub enum Language{#[default] English,Russian}
impl Language{
    pub const ALL:[Self;2]=[Self::English,Self::Russian];
    pub fn label(self)->&'static str{match self{Self::English=>"English",Self::Russian=>"Русский"}}
    pub fn code(self)->&'static str{match self{Self::English=>"en",Self::Russian=>"ru"}}
    pub fn parse(s:&str)->Option<Self>{match s.trim(){"en"=>Some(Self::English),"ru"=>Some(Self::Russian),_=>None}}
    pub fn text(self,en:&'static str)->&'static str{
        if self==Self::English{return en;}
        match en{
            "INFERNO  /  FOUNDATION"=>"INFERNO / ОСНОВА",
            "RUST CORE"=>"ЯДРО RUST",
            "GAME"=>"ИГРЫ","AI"=>"ИИ","HYBRID"=>"ГИБРИД","ASSETS"=>"РЕСУРСЫ","CODE"=>"КОД",
            "NODES"=>"НОДЫ","ANIMATION"=>"АНИМАЦИЯ","MATERIALS"=>"МАТЕРИАЛЫ","AUDIO"=>"ЗВУК","PROFILER"=>"ПРОФАЙЛЕР",
            "Game"=>"Игры","Ai"=>"ИИ","Hybrid"=>"Гибрид","Assets"=>"Ресурсы","Code"=>"Код","Nodes"=>"Ноды",
            "Animation"=>"Анимация","Materials"=>"Материалы","Audio"=>"Звук","Profiler"=>"Профайлер",
            "File"=>"Файл","View"=>"Вид","Settings"=>"Настройки","Language / Язык"=>"Language / Язык",
            "Reset demo scene"=>"Сбросить демо-сцену","Exit"=>"Выход","Hierarchy"=>"Иерархия",
            "Inspector"=>"Инспектор","Bottom dock"=>"Нижняя панель","AI assistant"=>"ИИ-ассистент",
            "Reset layout"=>"Сбросить компоновку","Neon glow"=>"Неоновое свечение","Preview quality"=>"Качество превью",
            "Balanced"=>"Баланс","▶ PLAY"=>"▶ ПУСК","Ⅱ PAUSE"=>"Ⅱ ПАУЗА","■ STOP"=>"■ СТОП",
            "Stopped"=>"Остановлено","Playing"=>"Запущено","Paused"=>"Пауза",
            "OE CPU reference / wgpu UI"=>"OE: CPU-превью / wgpu UI",
            "● CORE READY"=>"● ЯДРО ГОТОВО","ms"=>"мс","Logical RAM"=>"Учёт RAM","MiB"=>"МиБ",
            "Draws"=>"Вызовы отрисовки","GPU / VRAM / OS CPU: not sampled"=>"GPU / VRAM / CPU ОС: нет замеров",
            "WORKSPACE"=>"ИНСТРУМЕНТЫ","Scene"=>"Сцена","World / Hybrid"=>"Мир / Гибрид",
            "Resources"=>"Ресурсы","AI models / agents"=>"ИИ-модели / агенты","Node graph"=>"Граф нодов",
            "SCENE HIERARCHY"=>"ИЕРАРХИЯ СЦЕНЫ","▾ Physics Playground"=>"▾ Физическая сцена",
            "INSPECTOR"=>"ИНСПЕКТОР","Select a scene object"=>"Выберите объект сцены",
            "Transform"=>"Трансформация","Position"=>"Позиция","Scale"=>"Масштаб","Physics"=>"Физика",
            "Mass"=>"Масса","Radius"=>"Радиус","Restitution"=>"Упругость","Speed"=>"Скорость",
            "Read-only foundation"=>"Только чтение",
            "RESOURCES"=>"РЕСУРСЫ","CONSOLE"=>"КОНСОЛЬ","TASKS"=>"ЗАДАЧИ","TIMELINE"=>"ТАЙМЛАЙН",
            "AI LOGS"=>"ЖУРНАЛ ИИ","NETWORK"=>"СЕТЬ","AI ASSISTANT"=>"ИИ-АССИСТЕНТ",
            "Local assistant backend not connected."=>"Локальный ИИ пока не подключён.",
            "Model / tools / memory — planned"=>"Модель / инструменты / память — в планах",
            "PROJECT / ASSETS"=>"ПРОЕКТ / РЕСУРСЫ","Sphere mesh"=>"Меш сферы","Floor mesh"=>"Меш пола",
            "Procedural / 440 tris"=>"Процедурный / 440 треуг.","Procedural / 12 tris"=>"Процедурный / 12 треуг.",
            "4 resident colors"=>"4 цвета в памяти",
            "Importer baseline: PNG / limited GLB (registry pending)"=>"Импорт: PNG / ограниченный GLB (реестр в разработке)",
            "No Studio import jobs. Core task runtime available; integration pending."=>"Нет задач импорта. Подключение планировщика ядра в разработке.",
            "Animation timeline — not implemented."=>"Таймлайн анимации пока не реализован.",
            "No active AI backend."=>"Нет активного ИИ-бэкенда.",
            "Offline prototype. No network service."=>"Автономный прототип. Сеть не подключена.",
            "Objects"=>"Объекты","Inspect"=>"Свойства","Select an object first"=>"Сначала выберите объект",
            "Sphere mesh / Floor mesh / 4 materials"=>"Меш сферы / меш пола / 4 материала",
            "PNG / limited GLB importer; file browser pending"=>"Импорт PNG / ограниченный GLB; браузер файлов в разработке",
            "MAIN WORKSPACE"=>"РАБОЧАЯ ОБЛАСТЬ","Perspective"=>"Перспектива","CPU reference / unlit"=>"CPU / без света",
            "Click a sphere to select"=>"Нажмите на сферу",
            "Workspace registered. Module integration pending."=>"Рабочая область создана. Модуль пока не подключён.",
            "Return to live physics scene"=>"Вернуться к физической сцене",
            "OE Core / physics playground ready"=>"Ядро OE / физическая сцена готова",
            "INFERNO UI foundation / experimental"=>"Оболочка INFERNO / экспериментальная",
            "Language preference could not be saved"=>"Не удалось сохранить язык",
            "Preview performance"=>"Производительность превью","Average"=>"Среднее","Peak"=>"Максимум",
            "Preview updates"=>"Обновления превью",
            "Last 64 preview updates; CPU work, not GPU or display FPS."=>"Последние 64 обновления превью: время CPU, не GPU и не FPS экрана.",
            "No preview measurements yet."=>"Замеров превью пока нет.","Resource budget"=>"Бюджет ресурсов",
            "Logical core memory only; excludes OS and GPU allocations."=>"Только учтённая память ядра; без памяти ОС и GPU.",
            "Mesh"=>"Меш (модель)","Triangles"=>"треуг.","Material"=>"Материал",
            "Preview suspended"=>"Превью приостановлено",
            "Contact friction"=>"Трение контактов","Arena bounds (6 × 6)"=>"Границы арены (6 × 6)",
            "Logical walls; no wall meshes."=>"Невидимые физические стены.",
            "Kick selected sphere"=>"Толкнуть выбранную сферу","Impulse rejected (speed limit)"=>"Импульс отклонён (лимит скорости)",
            "Last simulation batch"=>"Последний пакет шагов","Floor contacts"=>"Контакты с полом","Wall contacts"=>"Контакты со стенами",
            "Sphere contact visits"=>"Обработки контактов сфер",
            "Animation timeline"=>"Таймлайн анимации","Open animation timeline"=>"Открыть таймлайн анимации",
            "Loop"=>"Повтор","Time"=>"Время","Separate demo clip; physics scene unchanged."=>"Отдельный демо-клип; физическая сцена не меняется.",
            "Edit selected keyframe"=>"Редактировать ключевой кадр","Rotation Z (rad)"=>"Вращение Z (рад)",
            "Linear"=>"Плавная","Step"=>"Пошаговая",
            "New demo project"=>"Новый демо-проект","Local projects"=>"Локальные проекты","Slot"=>"Слот",
            "Saved"=>"Сохранён","Empty"=>"Пусто","Save project"=>"Сохранить проект","Load project"=>"Загрузить проект",
            "Project storage unavailable"=>"Хранилище проектов недоступно","Confirm project action"=>"Подтверждение",
            "Start a new demo? Unsaved changes will be lost."=>"Создать новый демо-проект? Несохранённые изменения будут потеряны.",
            "Load saved project? Unsaved changes will be lost."=>"Загрузить проект? Несохранённые изменения будут потеряны.",
            "Save current scene and animation? Existing slot will be replaced."=>"Сохранить сцену и анимацию? Содержимое слота будет заменено.",
            "Confirm"=>"Подтвердить","Cancel"=>"Отмена","New demo project ready"=>"Новый демо-проект создан",
            "Project saved"=>"Проект сохранён","Project loaded"=>"Проект загружен","Project operation failed"=>"Ошибка операции с проектом",
            "Raster images and static GLB / OBJ / STL geometry"=>"Растровые изображения и статическая геометрия GLB / OBJ / STL","OBJ material library not imported"=>"Библиотека материалов OBJ пока не импортируется","Image"=>"Изображение","Select an imported image or model, then add it to the scene."=>"Выберите изображение или модель и добавьте в сцену.","Select an imported image or model below."=>"Выберите изображение или модель ниже.","Add image sprite to scene"=>"Добавить спрайт в сцену","Assign image as normal map"=>"Назначить изображение картой нормалей","Assign image to selected object"=>"Назначить изображение объекту","Choose a saved image in Assets and assign it to the selected object."=>"Выберите изображение в ресурсах и назначьте объекту.","Static objects and image sprites; no physics simulation in this editor yet."=>"Статические объекты и спрайты; физика пока не подключена.","Batch import"=>"Массовый импорт","PNG and restricted GLB (first mesh primitive only)"=>"PNG и ограниченный GLB (первый примитив меша)",
            "Select multiple files"=>"Выбрать несколько файлов","Drop files here or enter one file path per line."=>"Перетащите файлы или введите по одному пути на строку.",
            "Add files to queue"=>"Добавить файлы в очередь","Cancel waiting files"=>"Отменить ожидающие файлы",
            "Clear imported assets"=>"Очистить импортированные ресурсы","Imported"=>"Импортировано","Failed"=>"Ошибок","Queued"=>"В очереди",
            "Importing"=>"Импорт","Session assets only; project references and model viewport pending."=>"Ресурсы текущего сеанса; сохранение в проекте и просмотр модели в разработке.",
            "Open resource manager"=>"Открыть менеджер ресурсов",
            "Cancelled waiting files"=>"Отменено ожидающих файлов",
            "Saved asset library"=>"Сохранённая библиотека ресурсов",
            "Original files persist between launches. Open only needed assets."=>"Оригиналы сохраняются между запусками. Открывайте только нужные ресурсы.",
            "Library unavailable"=>"Библиотека недоступна","Refresh library"=>"Обновить библиотеку",
            "Scene insertion and project asset references pending."=>"Добавление на сцену и ссылки на ресурсы в проекте — в разработке.",
            "Embedded GLB texture"=>"Встроенная текстура GLB","Static geometry; common embedded material when supported. No skin animation."=>"Статическая геометрия; общий встроенный материал при поддержке. Без скелетной анимации.","Multiple GLB materials: geometry only"=>"Несколько материалов GLB: только геометрия","Additional GLB material channels not imported"=>"Дополнительные каналы материала GLB не импортированы","Embedded GLB material unavailable: geometry only"=>"Встроенный материал GLB недоступен: только геометрия","Solid preview triangles"=>"Треугольники объёмного предпросмотра","Decoded geometry; original GLB materials and animation not imported yet."=>"Геометрия модели; исходные материалы GLB и анимация пока не импортируются.","Add resource to scene"=>"Добавить ресурс в сцену","Add to scene"=>"В сцену","Wireframe preview triangles"=>"Треугольники каркасного превью","Yaw"=>"Поворот","Pitch"=>"Наклон","Zoom"=>"Масштаб просмотра",
            "Editable scene"=>"Редактируемая сцена","Static objects; no physics simulation in this editor yet."=>"Статические объекты; физика в этом редакторе пока не подключена.",
            "Add cube"=>"Добавить куб","Duplicate object"=>"Дублировать объект","Delete object"=>"Удалить объект",
            "Open scene editor"=>"Открыть редактор сцены","Add selected model to scene"=>"Добавить выбранную модель на сцену",
            "CPU preview up to 60000 triangles; original geometry unchanged."=>"CPU-превью до 60000 треугольников; исходная геометрия не изменяется.",
            "Add PNG sprite to scene"=>"Добавить PNG на сцену","Selected resource"=>"Выбранный ресурс",
            "Select an imported PNG or GLB below."=>"Выберите импортированный PNG или GLB ниже.",
            "Select a PNG or GLB above, then add it to the scene."=>"Выберите PNG или GLB выше, затем добавьте на сцену.",
            "Static objects and PNG sprites; no physics simulation in this editor yet."=>"Статические объекты и PNG-спрайты; физика в редакторе пока не подключена.",
            "Preview quality"=>"Качество предпросмотра","Auto"=>"Авто","Native"=>"Исходное","View construction grid"=>"Вспомогательная сетка вида","Full source geometry and textures"=>"Исходная геометрия и текстуры","CPU preview: full source geometry, no triangle reduction."=>"CPU-превью: вся исходная геометрия без сокращения треугольников.","Scene objects"=>"Объекты сцены","Rendering settings"=>"Настройки рендера","Camera settings"=>"Настройки камеры","Object properties"=>"Свойства объекта","Camera distance"=>"Расстояние камеры","Touch: one finger orbit, two fingers zoom/pan. Mouse: wheel zoom, middle/right drag pan."=>"Сенсор: один палец — вращение, два — зум и сдвиг. Мышь: колесо — зум, средняя/правая кнопка — сдвиг.","Uniform scale"=>"Пропорциональный масштаб","Reset scale"=>"Сбросить масштаб","Editor controls"=>"Настройки редактора","Large viewport"=>"Большой экран","CPU preview up to 1000000 triangles; original geometry unchanged."=>"CPU-превью до 1 000 000 треугольников; исходная геометрия не изменяется.",
            "Object material"=>"Материал объекта","Select an object"=>"Выберите объект",
            "Base color / alpha"=>"Цвет / альфа","Texture"=>"Текстура",
            "Choose a saved PNG in Assets and assign it to the selected object."=>"Выберите сохранённый PNG в ресурсах и назначьте выбранному объекту.",
            "Reset material"=>"Сбросить материал",
            "Alpha cutout only; PBR and smooth transparency pending."=>"Только альфа-отсечение; PBR и плавная прозрачность ещё не реализованы.",
            "Assign PNG to selected object"=>"Назначить PNG выбранному объекту",
            "CPU preview"=>"CPU-превью","GPU preview (experimental)"=>"GPU-превью (эксперимент)",
            "Directional light"=>"Направленный свет","Ambient"=>"Рассеянный свет",
            "Metallic"=>"Металличность","Roughness"=>"Шероховатость","PBR direct light"=>"PBR: прямой свет","Directional shadows"=>"Направленные тени",
            "HDR and post processing"=>"HDR и постобработка","Exposure (EV)"=>"Экспозиция (EV)",
            "Environment reflection"=>"Отражение окружения","Bloom gain"=>"Сила свечения","Bloom threshold"=>"Порог свечения",
            "Orbit"=>"Орбита","Move"=>"Перемещение","Rotate"=>"Вращение","Grid"=>"Сетка","Snap"=>"Привязка",
            "Undo transform"=>"Отменить трансформацию","Redo transform"=>"Повторить трансформацию",
            "Focus selected"=>"Фокус на объекте","Reset camera"=>"Сброс камеры",
            "Tap to select; drag handles or orbit. Rotation: Y for mesh, Z for sprite."=>"Коснитесь объекта; перетаскивайте оси или вращайте камеру. Вращение: Y для модели, Z для спрайта.",
            "Particle effects"=>"Эффекты частиц","Enable particle preview"=>"Включить частицы","Disable particle preview"=>"Выключить частицы",
            "Fire"=>"Огонь","Smoke"=>"Дым","Sparks"=>"Искры","Rain"=>"Дождь","Snow"=>"Снег","Magic"=>"Магия",
            "Pause effect"=>"Пауза эффекта","Play effect"=>"Запустить эффект","Restart effect"=>"Перезапустить эффект","Burst"=>"Выброс частиц",
            "Emitter at selected object"=>"Эмиттер на выбранном объекте","Rate"=>"Частиц в секунду","Lifetime"=>"Время жизни","Spread"=>"Разброс",
            "Start size"=>"Начальный размер","End size"=>"Конечный размер","Vertical acceleration"=>"Вертикальное ускорение",
            "Emitter position"=>"Положение эмиттера","Velocity"=>"Скорость","Start color"=>"Начальный цвет","End color"=>"Конечный цвет",
            "Particles"=>"Частицы","Dropped particles"=>"Пропущенные частицы","Session preview; GPU blend, CPU mask. No collisions."=>"Предпросмотр сеанса; смешивание GPU, маска CPU. Без столкновений.",
            "GPU worker frame time"=>"Время кадра GPU-потока","GPU frame pending"=>"GPU-кадр обрабатывается",
            "Worker render/readback; asset uploads still synchronous. Not display FPS."=>"Рендер и чтение в отдельном потоке; загрузка ресурсов синхронная. Это не FPS экрана.",
            "Geometry with embedded materials"=>"Геометрия со встроенными материалами","Joints"=>"Кости","Animation clips"=>"Клипы анимации","Character animation"=>"Анимация персонажа","Play clip"=>"Воспроизвести клип","Pause clip"=>"Пауза клипа","Stop clip"=>"Остановить клип","Loop clip"=>"Зациклить клип","Clip time"=>"Время клипа","Clip speed"=>"Скорость клипа","Bind pose"=>"Исходная поза","Skeleton has no animation clips"=>"В скелете нет клипов","CPU skinning preview; copies share the same source pose."=>"CPU-деформация; копии используют общую позу модели.","GLB animation or skin unsupported; static fallback"=>"Анимация или скелет GLB не поддерживается; статический предпросмотр",
            "Procedural sky"=>"Процедурное небо","Emission (HDR)"=>"Эмиссия (HDR)","Background color"=>"Цвет фона",
            "Light azimuth"=>"Азимут света","Light elevation"=>"Высота света",
            "Alpha mode"=>"Режим прозрачности","Opaque"=>"Непрозрачный","Mask"=>"Маска","Blend"=>"Смешивание",
            "Metallic and roughness affect PBR GPU mode only."=>"Металличность и шероховатость работают только в GPU PBR.",
            "Blend: sorted GPU surfaces, no cast shadows. CPU uses alpha mask fallback."=>"Смешивание: сортировка поверхностей на GPU, без отбрасывания теней. CPU использует маску.",
            "Normal map"=>"Карта нормалей","Remove normal map"=>"Убрать карту нормалей","Assign PNG as normal map"=>"Назначить PNG картой нормалей",
            "Normal maps use linear RGB, tangent +X and UV +Y. GPU PBR only."=>"Карты нормалей: линейный RGB, касательная +X и UV +Y. Только GPU PBR.",
            "Metallic and roughness affect PBR GPU mode only. Alpha cutout; no smooth blending."=>"Металличность и шероховатость работают только в GPU PBR. Альфа-отсечение без плавного смешивания.",
            "Enable GPU PBR in Game to preview lighting."=>"Включите GPU PBR в сцене для просмотра освещения.",
            "Camera orbit"=>"Поворот камеры","Camera elevation"=>"Наклон камеры",
            "Hardware GPU"=>"Аппаратный GPU","Software adapter"=>"Программный адаптер",
            "Tracked GPU resources"=>"Учтённые GPU-ресурсы",
            "GPU preview uses synchronous readback; not display FPS."=>"GPU-превью использует синхронное чтение; это не FPS экрана.",
            "CPU fallback"=>"Переход на CPU",
            "New scene project"=>"Новый проект сцены","New scene project ready"=>"Новый проект сцены создан",
            "Start a new scene? Unsaved changes will be lost."=>"Создать новую сцену? Несохранённые изменения будут потеряны.",
            "High"=>"Высокое","Ultra"=>"Ультра",
            "Balanced / 384×216"=>"Баланс / 384×216","High / 640×360"=>"Высокое / 640×360","Ultra / 960×540"=>"Ультра / 960×540",
            _=>en,
        }
    }
}
/// Read at most 16 bytes, ignore missing/corrupt preferences.
pub fn load(path:Option<&Path>)->Language{
    let Some(path)=path else{return Language::default();};
    let Ok(file)=fs::File::open(path)else{return Language::default();};
    let mut s=String::new();
    if file.take(16).read_to_string(&mut s).is_err(){return Language::default();}
    Language::parse(&s).unwrap_or_default()
}
pub fn save(path:Option<&Path>,lang:Language)->io::Result<()>{
    let Some(path)=path else{return Ok(());};
    if let Some(parent)=path.parent(){fs::create_dir_all(parent)?;}
    let tmp=path.with_extension("tmp");
    {let mut f=fs::File::create(&tmp)?;f.write_all(lang.code().as_bytes())?;f.sync_all()?;}
    fs::rename(tmp,path)
}
#[cfg(not(target_os="android"))]
pub fn desktop_path()->Option<PathBuf>{
    let env_path=|key:&str|std::env::var_os(key).filter(|v|!v.is_empty()).map(PathBuf::from);
    let base=if cfg!(target_os="windows"){env_path("APPDATA")}
        else if cfg!(target_os="macos"){env_path("HOME").map(|p|p.join("Library/Application Support"))}
        else{env_path("XDG_CONFIG_HOME").or_else(||env_path("HOME").map(|p|p.join(".config")))};
    base.map(|p|p.join("orvetra-studio").join("language.txt"))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn codes_and_translation(){
        for lang in Language::ALL{assert_eq!(Language::parse(lang.code()),Some(lang));}
        assert_eq!(Language::parse("xx"),None);
        assert_eq!(Language::Russian.text("Settings"),"Настройки");
        assert_eq!(Language::English.text("Settings"),"Settings");
        assert_eq!(Language::Russian.text("Ruins_Gate.glb"),"Ruins_Gate.glb");
    }
    #[test]fn cyrillic_glyphs_available(){
        let ctx=eframe::egui::Context::default();
        let _=ctx.run(eframe::egui::RawInput::default(),|ctx|{
            let font=eframe::egui::FontId::proportional(14.);
            assert!(ctx.fonts(|f|f.has_glyphs(&font,
                "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя")));
        });
    }
    #[test]fn preference_roundtrip(){
        let dir=std::env::temp_dir().join(format!("oe-studio-locale-{}",std::process::id()));
        let path=dir.join("language.txt");
        let _=fs::remove_dir_all(&dir);
        assert_eq!(load(Some(&path)),Language::English);
        save(Some(&path),Language::Russian).unwrap();
        assert_eq!(load(Some(&path)),Language::Russian);
        save(Some(&path),Language::English).unwrap();
        assert_eq!(load(Some(&path)),Language::English);
        fs::write(&path,b"invalid").unwrap();
        assert_eq!(load(Some(&path)),Language::English);
        fs::remove_dir_all(dir).unwrap();
    }
}
