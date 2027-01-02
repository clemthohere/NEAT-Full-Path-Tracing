import type { Definition, LaunchOptions, SettingsTab, ShownPath } from './types'

export interface PathFieldMeta {
  key: ShownPath
  label: string
  shortLabel: string
  optional?: boolean
  ext?: string
  help: string
}

export const pathFields: PathFieldMeta[] = [
  {
    key: 'gameDir',
    label: 'Game Folder',
    shortLabel: 'Game',
    help: 'Folder containing game_scarlett_master.exe',
  },
  {
    key: 'larpExe',
    label: 'NEAT Core (neat.exe)',
    shortLabel: 'neat.exe',
    ext: 'exe',
    help: 'Path to neat.exe',
  },
  {
    key: 'dataDir',
    label: 'Data Directory',
    shortLabel: 'Data',
    help: 'Saves and settings.ini',
  },
  {
    key: 'cacheDir',
    label: 'Shader Cache Directory',
    shortLabel: 'Cache',
    help: 'Compiled pipelines and unpacked textures',
  },
  {
    key: 'bindings',
    label: 'Mouse & Keyboard Bindings',
    shortLabel: 'Bindings',
    optional: true,
    ext: 'ini',
    help: 'Optional custom bindings.ini file',
  },
]

export type LaunchControlType = 'segmented' | 'select' | 'toggle' | 'integer'

export interface LaunchFieldMeta {
  key: keyof LaunchOptions
  label: string
  description: string
  control: LaunchControlType
  choices?: [string, string][]
  placeholder?: string
  unit?: string
  min?: number
  max?: number
}

/** Not a choice: the one console that NEAT runs the game as. Its row says so. */
export const onlyConsole = {
  key: 'console',
  label: 'Console',
  description: 'NEAT always runs the game as Xbox Series X, with its 4K picture and its graphics settings.',
  name: 'Xbox Series X',
}

export const launchFields: LaunchFieldMeta[] = [
  {
    key: 'display',
    label: 'Display',
    description: 'Which monitor the game opens on (sets LARP_DISPLAY). Primary display follows Windows.',
    control: 'select',
    choices: [
      ['default', 'Primary display'],
    ],
  },
  {
    key: 'allowTearing',
    label: 'Allow tearing (VRR, low latency)',
    description: 'Shows each frame at once, for the lowest latency and for G-SYNC or FreeSync. Turn it off if you see a horizontal tear line on a screen without variable refresh.',
    control: 'toggle',
  },
  {
    key: 'vsync',
    label: 'VSync',
    description: 'Shows frames only when the display refreshes, so nothing tears. Works with DLSS Frame Generation too where the driver supports it.',
    control: 'toggle',
  },
  {
    key: 'hdrAuto',
    label: 'Switch Windows HDR on for the game',
    description: 'Turns HDR on in Windows when the game starts and back off when it ends. Off: the game is in HDR only if Windows already is.',
    control: 'toggle',
  },
  {
    key: 'anisotropy',
    label: 'Anisotropic filtering',
    description: "Keeps roads, walls and floors sharp when you see them at a slant. 16× is the default; Game's own is what the console uses.",
    control: 'segmented',
    choices: [
      ['0', "Game's own"],
      ['2', '2×'],
      ['4', '4×'],
      ['8', '8×'],
      ['16', '16×'],
    ],
  },
  {
    key: 'anisotropyAll',
    label: 'Filter every surface',
    description: 'Also filters the textures that the game itself never does. We measured no visible difference at 4K, and about 100 MB more video memory.',
    control: 'toggle',
  },
  {
    key: 'mipBias',
    label: 'Texture sharpness',
    description: 'Which size of each texture is used. Standard fits it to the picture and to the upscaler. Sharper shows more detail and may shimmer.',
    control: 'select',
    choices: [
      ['stable', 'Standard'],
      ['-0.5', 'Sharper'],
      ['-1', 'Sharpest'],
      ['auto-soft', 'Softer while upscaling'],
    ],
  },
  {
    key: 'mirrorTrees',
    label: 'Trees in mirrors',
    description: 'How far away reflections still show real trees instead of flat stand-ins, against the console.',
    control: 'segmented',
    choices: [
      ['1', 'Console'],
      ['2', '2×'],
      ['4', '4×'],
      ['8', '8×'],
    ],
  },
  {
    key: 'perfOverlay',
    label: 'Performance overlay',
    description: 'Shows how fast the game runs from the start. In the game F9 goes through off, simple and full.',
    control: 'toggle',
  },
  {
    key: 'perfOverlaySize',
    label: 'Performance overlay detail',
    description: 'Simple is one line: frame rate, frame time, the slowest 1% and the size drawn. Full adds the graph, the card, the processor and memory.',
    control: 'segmented',
    choices: [
      ['small', 'Simple'],
      ['full', 'Full'],
    ],
  },
  {
    key: 'renderScale',
    label: 'Render scale (no upscaler)',
    description: 'How much of the resolution the game draws when no upscaler is on. The rest comes from its own temporal upscaler.',
    control: 'select',
    choices: [
      ['1', '100% (every pixel)'],
      ['0.9', '90%'],
      ['0.8', '80%'],
      ['0.67', '67% (as the console)'],
      ['0.5', '50%'],
    ],
  },
  {
    key: 'fineHair',
    label: 'Finer hair',
    description: 'Draws finer strand hair when upscaling is on. Default on; turn off for the console\'s thicker strands.',
    control: 'toggle',
  },
  {
    key: 'consoleDetail',
    label: 'Console-level detail',
    description: 'Disables NEAT\'s extended LOD, model, ped, texture and tree draw-distance boosts to match the console\'s baseline detail and reduce CPU/VRAM load.',
    control: 'toggle',
  },
  {
    key: 'rrModel',
    label: 'Ray Reconstruction model',
    description: 'Automatic takes the newest model that your driver runs: F from driver 580 on, E before it.',
    control: 'select',
    choices: [
      ['auto', 'Automatic'],
      ['F', 'F (newest)'],
      ['E', 'E (transformer)'],
      ['D', 'D (first transformer)'],
    ],
  },
  {
    key: 'rawShadows',
    label: 'Raw shadows',
    description: 'Shadows go to Ray Reconstruction without the console blur in front, so their edges are true. Off is the softer console way.',
    control: 'segmented',
    choices: [
      ['off', 'Off'],
      ['sun', 'Sun only'],
      ['all', 'Sun and lamps'],
    ],
  },
  {
    key: 'leafShadows',
    label: 'Leaf-shaped shadows',
    description: 'Leaves near you throw the shadow of a leaf. Off: of the whole triangle that the leaf is drawn on.',
    control: 'toggle',
  },
  {
    key: 'steadyLight',
    label: 'Steady light in the shade',
    description: "Light beside poles, window frames and curtains keeps still. Off: the game's own way, which flickers there.",
    control: 'toggle',
  },
  {
    key: 'hairNoise',
    label: 'Clean hair',
    description: "Hair without a net of small squares over it. Off: the game's own noise, which Ray Reconstruction enlarges.",
    control: 'toggle',
  },
  {
    key: 'hazeGuides',
    label: 'Clean glass in haze',
    description: 'Glass towers stay free of dark panes in dense haze. Off: Ray Reconstruction is not told of the haze.',
    control: 'toggle',
  },
  {
    key: 'nearMirrors',
    label: 'Clean chrome',
    description: 'Taps and other smooth things mirror what is close to them in its real light. Off: with small black and white squares.',
    control: 'toggle',
  },
  {
    key: 'lampShadows',
    label: 'Lamp shadows',
    description: 'Every lamp throws shadows, so none shines through walls and pillars. Off: only the lamps that the game picks.',
    control: 'segmented',
    choices: [
      ['off', 'Off'],
      ['on', 'On'],
      ['cars', 'On, cars too'],
    ],
  },
  {
    key: 'dsTriggers',
    label: 'DualSense adaptive triggers',
    description: 'Sends the game\'s own PS5 trigger effects to L2/R2 (gun resistance, the throttle notch in cars), with the PS5 rumble curve and the light bar. USB and Bluetooth; turns on by itself when a DualSense is connected.',
    control: 'toggle',
  },
  {
    key: 'dsTriggerStyle',
    label: 'Trigger style',
    description: 'Enhanced gives each kind of gun its own trigger pull, makes the brake pulse when the wheels lock, and lets you feel gear changes. Made from the mod by lagman. From the next start.',
    control: 'select',
    choices: [
      ['ps5', 'PS5 (game)'],
      ['enhanced', 'Enhanced'],
    ],
  },
  {
    key: 'dsTriggerStrength',
    label: 'Trigger strength',
    description: 'How stiff the adaptive triggers feel.',
    control: 'select',
    choices: [
      ['strong', 'Strong (PS5)'],
      ['medium', 'Medium'],
      ['weak', 'Weak'],
      ['off', 'Off'],
    ],
  },
  {
    key: 'dsCarFeel',
    label: 'Better car feeling',
    description: 'Off by default: feel the car in L2 and R2 of a DualSense. L2 shakes when the brakes lock, R2 when the wheels spin or the gear changes, and both on rough ground and in crashes. Needs DualSense Adaptive Triggers.',
    control: 'toggle',
  },
  {
    key: 'dsHaptics',
    label: 'DualSense haptics',
    description: 'Plays the game\'s PS5 haptic effects on the controller\'s actuators over USB and Bluetooth (with soft-knee limiter and low-CPU Bluetooth pacing).',
    control: 'toggle',
  },
  {
    key: 'dsHapticsStrength',
    label: 'Haptics strength',
    description: 'Strong is as loud as the game sets it for a PC, which clips the hardest effects.',
    control: 'segmented',
    choices: [
      ['light', 'Light'],
      ['normal', 'Normal'],
      ['strong', 'Strong'],
    ],
  },
  {
    key: 'dsRoadFeel',
    label: 'Road feel',
    description: 'Feel the road in the grips while you drive: asphalt, paving, dirt, gravel, grass, sand and mud each feel different, and more so the faster you go. Needs DualSense haptics. From the next start.',
    control: 'select',
    choices: [
      ['off', 'Off'],
      ['normal', 'Normal'],
      ['strong', 'Strong'],
    ],
  },
  {
    key: 'dsKnocks',
    label: 'Hits and doors',
    description: 'Feel it in the grips when you are hit on foot, and when the door of the car you just left falls shut. The game has no vibration for that door. Needs DualSense haptics. From the next start.',
    control: 'toggle',
  },
  {
    key: 'triggerFullLeft',
    label: 'L2 / LT full press at',
    description: 'Where the game counts the trigger as fully pressed. Lower it if a worn trigger no longer reaches the end: DS4Windows is not needed for that. Works with every controller. From the next start.',
    control: 'select',
    choices: [
      ['100', '100%'],
      ['90', '90%'],
      ['80', '80%'],
      ['70', '70%'],
      ['60', '60%'],
      ['50', '50%'],
      ['40', '40%'],
      ['30', '30%'],
      ['20', '20%'],
    ],
  },
  {
    key: 'triggerFullRight',
    label: 'R2 / RT full press at',
    description: 'Where the game counts the trigger as fully pressed. Lower it if a worn trigger no longer reaches the end: DS4Windows is not needed for that. Works with every controller. From the next start.',
    control: 'select',
    choices: [
      ['100', '100%'],
      ['90', '90%'],
      ['80', '80%'],
      ['70', '70%'],
      ['60', '60%'],
      ['50', '50%'],
      ['40', '40%'],
      ['30', '30%'],
      ['20', '20%'],
    ],
  },
  {
    key: 'dsTouchpad',
    label: 'Touchpad',
    description: '1-finger map pan, 2-finger pinch zoom, D-Pad swipes, and click-to-map. Split: a click on the right half opens the pause menu.',
    control: 'select',
    choices: [
      ['off', 'Click only'],
      ['map', 'Map pan & zoom'],
      ['swipes', 'Swipes only'],
      ['on', 'Map + swipes'],
      ['split', 'Map + swipes + split'],
    ],
  },
  {
    key: 'dsLightbar',
    label: 'Light bar',
    description: 'Dynamic follows the game (police lights flash red and blue, as on PS5).',
    control: 'select',
    choices: [
      ['dynamic', 'Dynamic (game)'],
      ['off', 'Off'],
      ['blue', 'Blue'],
      ['red', 'Red'],
      ['amber', 'Amber'],
      ['magenta', 'Magenta'],
      ['white', 'White'],
    ],
  },
  {
    key: 'xboxImpulseTriggers',
    label: 'Xbox impulse triggers',
    description: 'Drives Xbox One / Series trigger motors from vehicle acceleration, braking, wheel slip, gear shifts, and impacts.',
    control: 'toggle',
  },
  {
    key: 'mouseKeyboard',
    label: 'Mouse and keyboard',
    description: 'Off: only controllers reach the game, and nothing below applies.',
    control: 'toggle',
  },
  {
    key: 'gameLanguage',
    label: 'Game language',
    description: "Automatic takes the one of your regional format in Windows.",
    control: 'select',
    choices: [
      ['auto', 'Automatic'],
      ['en-US', 'English'],
      ['fr-FR', 'Français'],
      ['de-DE', 'Deutsch'],
      ['it-IT', 'Italiano'],
      ['es-ES', 'Español (España)'],
      ['es-MX', 'Español (México)'],
      ['pt-BR', 'Português (Brasil)'],
      ['pl-PL', 'Polski'],
      ['ru-RU', 'Русский'],
      ['ko-KR', '한국어'],
      ['zh-TW', '繁體中文'],
      ['zh-CN', '简体中文'],
    ],
  },
  {
    key: 'skipIntro',
    label: 'Skip intro movies',
    description: 'Jumps straight past startup logos to the title screen.',
    control: 'toggle',
  },
  {
    key: 'closeOnLaunch',
    label: 'Close the launcher on Play',
    description: 'Closes NEAT once the game starts to free its memory. Turn off to keep the Console and live stats open while playing; the game goes on when you close NEAT then.',
    control: 'toggle',
  },
  {
    key: 'weatherFix',
    label: 'Dynamic weather fix (experimental)',
    description: 'Fixes stuck weather locks, seasonal schedule progression, and day-0 forecast wraparound (ported from sov87/larp-weather-fix).',
    control: 'toggle',
  },
  {
    key: 'shaderToast',
    label: 'Compile banner',
    description: 'Shows over the picture that pipelines are being compiled, and how many are left.',
    control: 'toggle',
  },
  {
    key: 'mods',
    label: 'Load mods',
    description: 'Loads what is turned on under Mods. Turn off to check whether a mod causes a problem.',
    control: 'toggle',
  },
  {
    key: 'trophyNotice',
    label: 'Trophy notifications',
    description: 'Display an in-game toast banner when you unlock a trophy. Progress is tracked either way.',
    control: 'toggle',
  },
  {
    key: 'trophySound',
    label: 'Unlock chime',
    description: 'Volume and sound profile for trophy unlock notifications.',
    control: 'select',
    choices: [
      ['off', 'Off'],
      ['low', 'Low'],
      ['normal', 'Normal'],
      ['high', 'High'],
    ],
  },
  {
    key: 'parachuteGuard',
    label: 'Parachute mission fix',
    description: 'Turn on only if a mission with a parachute crashes.',
    control: 'toggle',
  },
  {
    key: 'highPriority',
    label: 'High Windows priority',
    description: 'Puts the game in front of other programs. It can help while something else keeps the processor busy, and slows that down.',
    control: 'toggle',
  },
  {
    key: 'subrenderWorkers',
    label: 'Subrender workers',
    description: 'Threads that record the picture for the graphics card. Automatic fits them to your processor.',
    control: 'select',
    choices: [
      ['0', 'Automatic'],
      ['5', '5'],
      ['6', '6'],
      ['7', '7'],
      ['8', '8'],
    ],
  },
  {
    key: 'streamBudget',
    label: 'Stream budget',
    description: 'Caps texture and geometry streaming memory requested by the title.',
    control: 'integer',
    min: 1,
    placeholder: 'Default',
    unit: 'MB',
  },
  {
    key: 'dstorageCacheGb',
    label: 'DirectStorage cache cap',
    description: 'Maximum decoded data kept in the DirectStorage disk cache.',
    control: 'integer',
    min: 0,
    placeholder: '8',
    unit: 'GB',
  },
  {
    key: 'ultimateEdition',
    label: 'Ultimate Edition',
    description: 'Owned add-on entitlement · 9PN4LLBR8RCH',
    control: 'toggle',
  },
  {
    key: 'viceCityPack',
    label: 'Vice City Pack',
    description: 'Owned add-on entitlement · 9PLVSSH8849X',
    control: 'toggle',
  },
]

export const settingsTabs: { id: SettingsTab; label: string }[] = [
  { id: 'graphics', label: 'Graphics' },
  { id: 'quality', label: 'Quality' },
  { id: 'upscaling', label: 'Upscaling & Frame Gen' },
  { id: 'keybinds', label: 'Controls' },
  { id: 'game', label: 'Game & Launcher' },
  { id: 'advanced', label: 'Advanced' },
]

export interface KeybindActionMeta {
  key: string
  label: string
  pad: string
  description: string
  /** The game takes no second key for it. */
  oneKey?: true
}

export interface KeybindGroupMeta {
  title: string
  collapsible?: boolean
  actions: KeybindActionMeta[]
}

export const sprintModeOptions: SegmentedOption[] = [
  { value: 'tap', label: 'Tap A' },
  { value: 'holda', label: 'Hold A' },
  { value: 'click', label: 'Click LS' },
  { value: 'hold', label: 'Hold LS' },
]

export const promptStyleOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Follow Input' },
  { value: 'keys', label: 'PC Keys' },
  { value: 'xbox', label: 'Xbox' },
  { value: 'playstation', label: 'PlayStation' },
]

export const autoCenterOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Delay (1.5s)' },
  { value: 'off', label: 'Off' },
  { value: 'on', label: 'Stock' },
]

/** Keys that the game never gets, and what they do instead. */
export const programKeys: Record<string, string> = {
  F9: 'shows the performance overlay',
  F10: 'opens the settings',
}

export const keybindGroups: KeybindGroupMeta[] = [
  {
    title: 'Native PC Actions',
    actions: [
      { key: 'Headlights', label: 'Headlights', pad: 'Native', description: 'Toggles vehicle headlights without ducking (H by default).', oneKey: true },
      { key: 'QuickThrow', label: 'Quick Throw / Detonate', pad: 'Native', description: 'Throws equipped throwable while aiming and detonates explosives (G by default).', oneKey: true },
      { key: 'SwitchShoulder', label: 'Swap Camera Shoulder', pad: 'Native', description: 'Swaps left/right aiming shoulder without jumping (X by default).', oneKey: true },
      { key: 'Dive', label: 'Dive Underwater', pad: 'Native', description: 'Dives underwater while swimming (Ctrl by default).', oneKey: true },
      { key: 'VehicleAim', label: 'Drive-By Aim', pad: 'Native', description: 'Aims from cars and boats without braking or opening the Weapon Wheel (RMB by default).', oneKey: true },
      { key: 'Focus', label: 'Focus / Special Ability', pad: 'LS+RS', description: 'Single-button Focus / Special trigger (CapsLock or Mouse4 by default).' },
    ],
  },
  {
    title: 'Vehicles & Aircraft',
    actions: [
      { key: 'Horn', label: 'Horn', pad: 'Car LS', description: 'Sounds the horn while driving (N by default).', oneKey: true },
      { key: 'Handbrake', label: 'Handbrake', pad: 'Car A', description: 'Car handbrake while driving; Space stays Jump on foot and boats.', oneKey: true },
      { key: 'AircraftYawLeft', label: 'Aircraft Yaw Left', pad: 'Air X', description: 'Rudder yaw left while flying planes, helicopters, or blimps (Q by default).', oneKey: true },
      { key: 'AircraftYawRight', label: 'Aircraft Yaw Right', pad: 'Air B', description: 'Rudder yaw right while flying planes, helicopters, or blimps (E by default).', oneKey: true },
      { key: 'AircraftPitchForward', label: 'Aircraft Pitch Forward', pad: 'Air LS', description: 'Lowers the nose (Shift by default). With a key for both ways, forward and back are the throttle.' },
      { key: 'AircraftPitchBack', label: 'Aircraft Pitch Back', pad: 'Air LS', description: 'Raises the nose (Ctrl by default).' },
      { key: 'AircraftGear', label: 'Landing Gear', pad: 'Air LS click', description: 'Landing gear up or down (G by default).', oneKey: true },
    ],
  },
  {
    title: 'Movement & Sprint',
    actions: [
      { key: 'MoveUp', label: 'Move Forward / Accelerate', pad: 'LS Up', description: 'Walk, run, or accelerate vehicles forward.' },
      { key: 'MoveDown', label: 'Move Backward / Brake', pad: 'LS Down', description: 'Walk backward or brake/reverse vehicles.' },
      { key: 'MoveLeft', label: 'Move Left / Steer Left', pad: 'LS Left', description: 'Strafe or steer left.' },
      { key: 'MoveRight', label: 'Move Right / Steer Right', pad: 'LS Right', description: 'Strafe or steer right.' },
      { key: 'Sprint', label: 'Auto-Sprint Key (Optional)', pad: 'Sprint', description: 'Optional extra auto-sprint key (Shift already sprints via A on Classic scheme).' },
    ],
  },
  {
    title: 'Combat & Actions',
    actions: [
      { key: 'RT', label: 'Fire / Attack', pad: 'RT', description: 'Primary trigger (shoot on foot, fire in vehicles).' },
      { key: 'LT', label: 'Aim / Brake', pad: 'LT', description: 'Left trigger (aim on foot, cinematic speed down).' },
      { key: 'A', label: 'Run / Sprint / Confirm', pad: 'A', description: 'Hold Shift to run/sprint on Classic scheme; Enter confirms menus.' },
      { key: 'B', label: 'Reload / Cancel / Melee', pad: 'B', description: 'Reload weapon, melee, or go back in menus.' },
      { key: 'X', label: 'Jump / Climb / Boat Jump', pad: 'X', description: 'Jump, climb, boat jump, or Cinematic Auto Drive.' },
      { key: 'Y', label: 'Enter / Exit Vehicle', pad: 'Y', description: 'Enter, hijack, or exit vehicles.' },
      { key: 'LB', label: 'Weapon Wheel', pad: 'LB', description: 'Hold Tab for Weapon Wheel (mouse selects; scroll cycles items).' },
      { key: 'RB', label: 'Cover / Car Fire', pad: 'RB', description: 'Take cover on foot or fire from vehicles.' },
      { key: 'LS', label: 'Crouch', pad: 'LS', description: 'Crouch on foot. The horn and the landing gear have keys of their own.' },
      { key: 'RS', label: 'Look Behind', pad: 'RS', description: 'Look behind on foot and in vehicles (C or Middle Click).' },
    ],
  },
  {
    title: 'Menus & D-Pad',
    actions: [
      { key: 'Menu', label: 'Pause Menu', pad: 'Menu', description: 'Opens the game pause menu and map.' },
      { key: 'View', label: 'Map / View', pad: 'View', description: 'Sends the View button to open the map. Hold D-Pad Down and press Space for Quick Navigation camera cycling; press your First Person hotkey (F7 by default) for first-person view.' },
      { key: 'DpadUp', label: 'D-Pad Up / Phone', pad: 'D-Up', description: 'Opens phone / navigates up.' },
      { key: 'DpadDown', label: 'D-Pad Down', pad: 'D-Down', description: 'Hold for Quick Navigation. Press Space while holding to cycle cameras.' },
      { key: 'DpadLeft', label: 'D-Pad Left', pad: 'D-Left', description: 'Left contextual action / radio.' },
      { key: 'DpadRight', label: 'Interact / D-Pad Right', pad: 'D-Right', description: 'Context interact, partner menu, and headlights fallback (E or Right).' },
    ],
  },
  {
    title: 'NEAT Hotkeys',
    actions: [
      { key: 'ToggleOnFoot', label: 'Keyboard Driving (Hotkey)', pad: 'Hotkey', description: 'Switches keys between driving and on-foot actions (F11 by default; clear to disable).' },
      { key: 'ToggleCursorLock', label: 'Release Mouse (Hotkey)', pad: 'Hotkey', description: 'Releases the mouse from the game window and takes it back (F12 by default; clear to disable).' },
      { key: 'ToggleFirstPerson', label: 'First Person (Hotkey)', pad: 'Hotkey', description: 'Toggles first-person camera on foot and in vehicles (F7 by default; clear to disable).' },
      { key: 'CycleAutoCenter', label: 'Vehicle Auto-Center (Hotkey)', pad: 'Hotkey', description: 'Cycles vehicle camera auto-center mode (F8 by default; clear to disable).' },
    ],
  },
  {
    title: 'Minigame Right-Stick Controls',
    collapsible: true,
    actions: [
      { key: 'RightStickMouse', label: 'Hold for Mouse Right-Stick', pad: '360° RS', description: 'Hold Alt to steer the 360° Right Stick with mouse during hotwiring, lockpicking, or fishing (auto-activates in detected minigames).', oneKey: true },
      { key: 'LookUp', label: 'Right Stick Up', pad: 'RS Up', description: 'Keyboard Right Stick up fallback (I by default).' },
      { key: 'LookDown', label: 'Right Stick Down', pad: 'RS Down', description: 'Keyboard Right Stick down fallback (K by default).' },
      { key: 'LookLeft', label: 'Right Stick Left', pad: 'RS Left', description: 'Keyboard Right Stick left fallback (J by default).' },
      { key: 'LookRight', label: 'Right Stick Right', pad: 'RS Right', description: 'Keyboard Right Stick right fallback (L by default).' },
    ],
  },
]

/** A group of rows on a page of the settings. All that shows, finds, counts or resets rows goes through this list. */
export interface FieldSection {
  tab: SettingsTab
  /** Without one the rows follow the head of the page. */
  title?: string
  /** What the group is called in the search, and other words that find it. */
  words: string
  keys: string[]
  /** Folded away until it is opened, with this line beside its name. */
  folded?: string
}

export const sections: FieldSection[] = [
  {
    tab: 'graphics',
    words: 'Display screen monitor window ultrawide',
    keys: ['console', 'path_tracing', 'display_mode', 'display', 'resolution', 'hud_placement', 'frame_rate', 'vsync', 'allowTearing', 'gamma'],
  },
  {
    tab: 'graphics',
    title: 'HDR',
    words: 'HDR brightness nits oled renodx dolby vision photopic',
    keys: [
      'hdr',
      'hdrAuto',
      'dolby_vision',
      'hdr_tonemap',
      'hdr_peak_nits',
      'hdr_game_nits',
      'hdr_ui_nits',
      'hdr_paper_white',
      'hdr_gamut_target',
    ],
  },
  {
    tab: 'graphics',
    title: 'HDR Color Grading',
    words: 'HDR color grading tone oled renodx photopic scotopic bloom flares vignette',
    folded: 'Exposure, contrast, saturation, local exposure, and RenoDX.4 post-processing',
    keys: [
      'hdr_exposure',
      'hdr_highlights',
      'hdr_shadows',
      'hdr_contrast',
      'hdr_saturation',
      'hdr_blowout',
      'hdr_black_floor',
      'hdr_grade_strength',
      'hdr_scotopic_shift',
      'hdr_local_exposure_shadow',
      'hdr_local_exposure_highlight',
      'hdr_local_exposure_detail',
      'hdr_bloom',
      'hdr_lens_flares',
      'hdr_dynamic_gradient',
      'hdr_vignette',
    ],
  },
  {
    tab: 'graphics',
    title: 'Textures, Reflections & Lamps',
    words: 'Textures anisotropic filtering mip af sharp reflections mirrors lamps shadows lights walls',
    keys: ['texture_detail', 'anisotropy', 'anisotropyAll', 'mipBias', 'mirrorTrees', 'lampShadows'],
  },
  {
    tab: 'graphics',
    title: 'Post-Processing & Screen Effects',
    words: 'Post processing screen effects blur yellow tint color',
    keys: [
      'motion_blur',
      'motion_blur_limit',
      'motion_blur_scale',
      'depth_of_field',
      'vignette',
      'aim_vignette',
      'dark_edges',
      'heat_haze',
      'yellow_filter',
    ],
  },
  {
    tab: 'graphics',
    title: 'World & Camera',
    words: 'World crowd traffic draw distance camera fov first person third person console detail lod',
    keys: ['consoleDetail', 'draw_scale', 'crowd_density', 'traffic_density', 'first_person', 'first_person_fov', 'third_person_fov'],
  },
  {
    tab: 'graphics',
    title: 'Performance Overlay',
    words: 'Performance overlay hud fps figures F9',
    keys: ['perfOverlay', 'perfOverlaySize', 'panel_scale', 'panel_side'],
  },
  {
    tab: 'upscaling',
    title: 'Upscaling',
    words: 'Upscaling dlss dlaa render scale hair',
    keys: ['upscaler', 'upscaler_mode', 'upscaler_sharpening', 'fineHair', 'renderScale'],
  },
  {
    tab: 'upscaling',
    title: 'Ray Reconstruction',
    words: 'Ray reconstruction denoiser dlss rr shadows reflections flicker flashing light hair noise squares haze fog glass chrome tap mirror',
    keys: ['ray_reconstruction', 'rrModel', 'rr_raw', 'reflection_rays', 'nearMirrors', 'rawShadows', 'leafShadows', 'steadyLight', 'hairNoise', 'hazeGuides'],
  },
  {
    tab: 'upscaling',
    title: 'Frame Generation & Latency',
    words: 'Frame generation latency reflex fg mfg',
    keys: ['frame_generation', 'frame_generator', 'reflex'],
  },
  {
    tab: 'keybinds',
    title: 'Controller & Feedback',
    words: 'DualSense Xbox controller gamepad triggers impulse haptics vibration rumble lightbar touchpad',
    keys: [
      'vibration_strength',
      'trigger_vibration_strength',
      'xboxImpulseTriggers',
      'dsTriggers',
      'dsTriggerStyle',
      'dsTriggerStrength',
      'dsCarFeel',
      'dsHaptics',
      'dsHapticsStrength',
      'dsRoadFeel',
      'dsKnocks',
      'triggerFullLeft',
      'triggerFullRight',
      'dsTouchpad',
      'dsLightbar',
    ],
  },
  {
    tab: 'keybinds',
    title: 'Mouse & Keyboard',
    words: 'Mouse keyboard input brake throttle lt rt strength',
    keys: ['mouseKeyboard', 'lt_strength', 'rt_strength'],
  },
  {
    tab: 'game',
    title: 'Game',
    words: 'Game language intro weather rain mods mission power idle pause quit',
    keys: ['gameLanguage', 'skipIntro', 'exit_game_menu', 'pause_idle', 'weatherFix', 'rain_fix', 'mods', 'parachuteGuard'],
  },
  {
    tab: 'game',
    title: 'Trophies',
    words: 'Trophies trophy achievements notice sound chime',
    keys: ['trophyNotice', 'trophySound'],
  },
  {
    tab: 'game',
    title: 'Starting the Game',
    words: 'Start launch close priority compile',
    keys: ['closeOnLaunch', 'shaderToast', 'highPriority'],
  },
  {
    tab: 'advanced',
    title: 'Engine & Performance Tuning',
    words: 'Engine performance tuning advanced',
    keys: ['subrenderWorkers', 'streamBudget', 'dstorageCacheGb', 'taa'],
  },
  {
    tab: 'advanced',
    title: 'Entitlements',
    words: 'Entitlements add-on dlc edition',
    keys: ['ultimateEdition', 'viceCityPack'],
  },
]

export function sectionsOf(tab: SettingsTab): FieldSection[] {
  return sections.filter(section => section.tab === tab)
}

export const gameTabPathKeys: ShownPath[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir', 'bindings']

/**
 * Settings of the program that are left out on purpose: another row does the same (graphics_preset, scaling_mode,
 * sync_interval), they are for other cards (upscaler_sharpener), or the native program does nothing with them yet.
 */
export const hiddenSettings: string[] = [
  'graphics_preset',
  'scaling_mode',
  'sync_interval',
  'upscaler_sharpener',
  'neural_rendering',
  'neural_rendering_scale',
  'beer_rr',
  'rr_rt_blend',
  'rt_ultra',
]

/** Friendly player-facing description overrides for common settings.ini fields. */
export const friendlyDescriptions: Record<string, string> = {
  display_mode: 'Borderless fills the whole monitor with Direct Flip and instant Alt+Tab (default). Windowed uses a standard movable frame. Alt+Enter toggles anytime.',
  hdr: 'HDR10 output (BT.2020 PQ) with RenoDX.4 PhotopicDRT. Needs an HDR display; without one the picture stays SDR.',
  dolby_vision: 'Opt-in Windows Dolby Vision metadata isolation. Off sends standard HDR10 metadata; Auto suppresses it when Windows reports Dolby Vision active; On always suppresses it.',
  path_tracing: 'Multi-bounce path tracing — global illumination, ambient occlusion, specular reflections, volumetric fog, and per-light shadows. Requires DLSS and enables Ray Reconstruction automatically.',
  hdr_tonemap: 'RenoDX.4 tone mapper: PhotopicDRT (default), PsychoV-37, Vanilla+, Vanilla, or SDR inside HDR.',
  hdr_peak_nits: 'Peak brightness in nits (48–10000). Default uses automatic display peak brightness from Windows.',
  hdr_game_nits: 'Scene diffuse white in nits (203 is the reference). Independent of HUD brightness.',
  hdr_ui_nits: 'Game HUD and menu brightness in HDR (48–500 nits, 203 default).',
  hdr_paper_white: 'NEAT F9/F10 overlay brightness in HDR (80–500 nits, 150 default).',
  hdr_gamut_target: 'Target display gamut for PhotopicDRT (Auto detects your display EDID gamut, or force DCI-P3 / BT.2020).',
  resolution: 'Output display resolution, including 16:10, 21:9, 32:10, 32:9, and custom even W×H sizes (640–7680 × 360–4320). Auto fits the largest game resolution to your screen (up to 4K) while respecting any resolution chosen in-game.',
  hud_placement: "Where the HUD, menus, and mini-game HUD sit on screens wider than 16:9: centered in a 16:9 frame or at the screen edges. Backgrounds, the map, and fades always fill the screen. Takes effect on next launch.",
  frame_rate: 'Maximum rendered FPS cap (preset or any integer 10–1000). Frame Generation multiplies on top of this limit.',
  upscaler: 'Render at a lower internal resolution and reconstruct cleanly with NVIDIA DLSS.',
  upscaler_mode: 'Higher quality renders more native pixels; Performance gives more FPS. Use the Render Scale slider below for any value from 33% to 100%.',
  ray_reconstruction: "NVIDIA's AI denoiser for ray-traced light, shadows and reflections. Needs nvngx_dlssd.dll from Runtimes.",
  rr_raw: 'Reflections at the full size that is drawn, given to Ray Reconstruction untouched. The sharpest picture; Off is faster.',
  reflection_rays: 'Full traces every reflection. Game looks in the picture first and traces only the rest, which is faster.',
  upscaler_sharpening: 'Post-upscale sharpening strength, from off to 1.0.',
  frame_generation: 'Adds AI frames between the drawn ones. DLSS 3× and more need an RTX 50 card; Auto picks the number that fits your display. XeSS runs at 2×.',
  frame_generator: 'DLSS for RTX 40 and 50 cards. XeSS for RTX 20 and 30 cards.',
  reflex: 'Reduces input latency, especially helpful with DLSS Frame Generation.',
  texture_detail: 'Lowering texture detail saves VRAM on 8 GB GPUs.',
  motion_blur: 'Camera and object motion blur.',
  motion_blur_limit: 'The longest that a blur can get. The game has 16.',
  motion_blur_scale: 'How strong the blur is. 1 is as the game has it.',
  depth_of_field: 'Blurs what is out of focus. Cutscenes only keeps gameplay sharp while preserving cinematic blur in cutscenes.',
  vignette: 'Darkens the corners of the picture.',
  aim_vignette: 'Darkens the edges while you aim or move fast (game build 1.0.2.1).',
  dark_edges: 'Darkens the top, the bottom and the sides of the picture.',
  heat_haze: 'Air shimmers over hot ground.',
  yellow_filter: "How much of the game's warm yellow-green tint stays. 100% is the game's own look, 0% takes it all away.",
  taa: "The game's own edge smoothing. An upscaler takes its place.",
  first_person: "Shows the game through the character's eyes, on foot and while driving. Your First Person hotkey (F7 by default) changes it anytime (game build 1.0.2.1).",
  first_person_fov: 'How wide the first-person view is. Zooming in still works.',
  third_person_fov: 'How wide the third-person camera view is (70°–120°). Aiming and cutscenes keep their own zoom.',
  exit_game_menu: 'Adds Exit Game under Pause → Game with the native QUIT GAME? dialog showing when your last autosave was written.',
  pause_idle: 'Lowers the frame rate to 5 FPS while paused or with F10 open after you leave the mouse, keyboard, and controller idle. Wakes immediately on any input.',
  panel_scale: 'Size of the F9 overlay. Large sizes shrink to fit the screen.',
  panel_side: 'The corner of the screen that the F9 overlay is in.',
  hdr_exposure: 'Linear exposure multiplier before tone mapping (1.00 neutral).',
  hdr_highlights: 'Highlight adjustment (50 neutral). PhotopicDRT and PsychoV-37.',
  hdr_shadows: 'Shadow adjustment (50 neutral). PhotopicDRT and PsychoV-37.',
  hdr_contrast: 'Contrast around mid gray (50 neutral). PhotopicDRT and PsychoV-37.',
  hdr_saturation: 'Global saturation (50 neutral). PhotopicDRT and PsychoV-37.',
  hdr_blowout: 'Desaturates the brightest highlights toward white (0 off). PhotopicDRT only.',
  hdr_black_floor: 'Shadow toe / flare adjustment (0 neutral, higher deepens near-black shadow falloff). PhotopicDRT only.',
  hdr_grade_strength: "How much of the game's own color grade is kept (100 all).",
  hdr_scotopic_shift: 'Strength of the dark-area blue shift toward rod tint (100 keeps game strength, 0 removes it).',
  hdr_local_exposure_shadow: 'Modulates local exposure shadow contrast toward neutral (100 keeps game value, 0 disables it).',
  hdr_local_exposure_highlight: 'Modulates local exposure highlight contrast toward neutral (100 keeps game value, 0 disables it).',
  hdr_local_exposure_detail: 'Modulates local exposure detail contrast toward neutral (100 keeps game value, 0 disables it).',
  hdr_bloom: 'Strength of the game\'s bloom blend (100 keeps game strength, 0 removes it).',
  hdr_lens_flares: 'Strength of lens flares and star glare (100 keeps game strength, 0 removes it).',
  hdr_dynamic_gradient: 'Strength of directional screen tint and graduated darkening (100 keeps game strength, 0 removes it).',
  hdr_vignette: 'Vignette strength in HDR (100 keeps game setting, 0 removes it). Requires Vignette on.',
  draw_scale: 'How far objects and grass are drawn. Below 100% cuts CPU draw calls in the city.',
  crowd_density: 'How many pedestrians spawn. Lower cuts CPU AI and draw load.',
  traffic_density: 'How many road and parked vehicles spawn. Lower cuts CPU simulation and draw load.',
  gamma: 'Display brightness curve. Console default is 15 (2.40γ).',
  vibration_strength: 'Master vibration strength for rumble motors, DualSense haptics, and Xbox impulse triggers (0% off, 100% default, up to 200% boosts weak grip rumble; DualSense haptics cap at 100%).',
  trigger_vibration_strength: 'Xbox impulse trigger motor strength for vehicle throttle, braking, wheel slip, and impacts (0% off, 100% default).',
  lt_strength: 'How strongly keyboard Brake / Reverse (LT) presses the virtual trigger (5%–100%, 100% default).',
  rt_strength: 'How strongly keyboard Accelerate (RT) presses the virtual trigger (5%–100%, 100% default).',
}

/** What the levels of path tracing do: `PROFILES` in native/crates/hustler-pc/src/render/paths.rs (parity.rs compares them). */
export const pathTracingLevels = [
  { value: 'light', label: 'Light', paths: '1, on every other pixel', bounces: 3, hint: '1 path on every other pixel' },
  { value: 'normal', label: 'Normal', paths: '1', bounces: 6, hint: '1 path per pixel' },
  { value: 'high', label: 'High', paths: '2', bounces: 6, hint: 'Up to 2 paths per pixel' },
  { value: 'max', label: 'Max', paths: '4', bounces: 8, hint: 'Up to 4 paths per pixel' },
]

export interface SegmentedOption {
  value: string
  label: string
  matches?: string[]
  disabled?: boolean
  title?: string
}

export const segmentedTitleControls: Record<string, SegmentedOption[]> = {
  display_mode: [
    { value: 'default', label: 'Borderless', matches: ['default', 'borderless'] },
    { value: 'windowed', label: 'Windowed' },
  ],
  hud_placement: [
    { value: 'default', label: 'Centered', matches: ['default', 'centered'] },
    { value: 'screen edges', label: 'Screen edges' },
  ],
  hdr: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: 'on', label: 'On' },
  ],
  dolby_vision: [
    { value: 'default', label: 'Off', matches: ['default', 'off'] },
    { value: 'auto', label: 'Auto' },
    { value: 'on', label: 'On' },
  ],
  hdr_gamut_target: [
    { value: 'default', label: 'Auto', matches: ['default', 'auto'] },
    { value: 'dci_p3', label: 'DCI-P3' },
    { value: 'bt2020', label: 'BT.2020' },
  ],
  path_tracing: [
    { value: 'off', label: 'Off' },
    { value: 'light', label: 'Light' },
    { value: 'normal', label: 'Normal', matches: ['default', 'normal'] },
    { value: 'high', label: 'High' },
    { value: 'max', label: 'Max' },
  ],
  frame_rate: [
    { value: '20', label: '20' },
    { value: '30', label: '30', matches: ['default', '30'] },
    { value: '40', label: '40' },
    { value: '60', label: '60' },
    { value: '120', label: '120' },
    { value: '144', label: '144' },
    { value: '240', label: '240' },
  ],
  upscaler: [
    { value: 'off', label: 'Off' },
    { value: 'dlss', label: 'DLSS', matches: ['default', 'dlss'] },
  ],
  ray_reconstruction: [
    { value: 'off', label: 'Off' },
    { value: 'on', label: 'On', matches: ['default', 'on'] },
  ],
  reflection_rays: [
    { value: 'game', label: 'Game' },
    { value: 'full', label: 'Full', matches: ['default', 'full'] },
  ],
  frame_generation: [
    { value: 'off', label: 'Off', matches: ['default', 'off'] },
    { value: '2x', label: '2×' },
    { value: '3x', label: '3×' },
    { value: '4x', label: '4×' },
    { value: '5x', label: '5×' },
    { value: '6x', label: '6×' },
    { value: 'auto', label: 'Auto' },
  ],
  frame_generator: [
    { value: 'dlss', label: 'DLSS', matches: ['default', 'dlss'] },
    { value: 'xess', label: 'XeSS' },
  ],
  reflex: [
    { value: 'off', label: 'Off' },
    { value: 'on', label: 'On', matches: ['default', 'on'] },
    { value: 'boost', label: 'Boost' },
  ],
  texture_detail: [
    { value: 'full', label: 'Full', matches: ['default', 'full'] },
    { value: '1 level down', label: '−1 Level' },
    { value: '2 levels down', label: '−2 Levels' },
  ],
  taa: [
    { value: '0', label: 'Off (0)' },
    { value: '1', label: '1', matches: ['default', '1'] },
    { value: '2', label: '2' },
  ],
  motion_blur: [
    { value: 'off', label: 'Off' },
    { value: 'on', label: 'On', matches: ['default', 'on'] },
  ],
  depth_of_field: [
    { value: 'off', label: 'Off' },
    { value: 'cutscenes', label: 'Cutscenes only' },
    { value: 'on', label: 'On', matches: ['default', 'on'] },
  ],
  pause_idle: [
    { value: 'off', label: 'Off', matches: ['default', 'off'] },
    { value: '1 min', label: '1 min' },
    { value: '5 min', label: '5 min' },
  ],
  panel_side: [
    { value: 'left', label: 'Left' },
    { value: 'right', label: 'Right', matches: ['default', 'right'] },
  ],
}

/** The game's own sizes (`TITLE_SIZES` in native/crates/larp-game/src/settings.rs), largest first. */
const titleSizes: readonly [number, number][] = [[3840, 2160], [2560, 1440], [1920, 1080], [1664, 936], [1280, 720]]

/**
 * What Resolution on Auto resolves to (`auto_size` in src-tauri/src/hardware.rs); undefined while unknown.
 * Ported from Tequila v1.1.0 (`recompdev/tequila`, `156812b6`), adapted to NEAT's Series X profile.
 */
export function autoResolution(
  launch: { ultrawide: boolean },
  display?: { displayWidth?: number | null; displayHeight?: number | null } | null,
  inFile?: string | null,
): string | undefined {
  if (inFile && !(launch.ultrawide && titleSizes.some(([w, h]) => `${w}x${h}` === inFile))) return inFile
  const width = display?.displayWidth
  const height = display?.displayHeight
  if (!width || !height) return undefined
  if (launch.ultrawide) return `${width}x${height}`
  const [w, h] = titleSizes.find(([tw, th]) => tw <= Math.min(width, 3840) && th <= height) ?? titleSizes[titleSizes.length - 1]
  return `${w}x${h}`
}

/** Saved choices that are no longer offered, for the game does nothing with them: DLSS takes their place. */
const removedChoices: Record<string, string[]> = { upscaler: ['fsr', 'xess'], frame_generator: ['fsr'] }

export function offeredChoice(key: string, value: string): string {
  return removedChoices[key]?.includes(value) ? 'dlss' : value
}

/** The same for all that a setup says. */
export function offeredChoices(settings: Record<string, string>): Record<string, string> {
  return Object.fromEntries(Object.entries(settings).map(([key, value]) => [key, offeredChoice(key, value)]))
}

export function isBinarySwitchDef(def: Definition): boolean {
  return def.choices.length === 2 && def.choices.includes('off') && def.choices.includes('on')
}

/** Settings with this many steps get a slider in the place of a list. */
export function isSliderDef(def: Definition): boolean {
  return def.choices.length > 12 || def.key === 'upscaler_sharpening'
}

export function advancedGroup({ key }: Definition): string {
  if (key.includes('shadow') || key.startsWith('rt_') || key === 'bvh_quality') return 'Shadows & Ray Tracing'
  if (
    /(lighting|illumination|transmission|subsurface|volumetrics|lens_flares|timecycle)/.test(key) &&
    !key.startsWith('water_')
  ) {
    return 'Lighting & Global Illumination'
  }
  if (/(water|mirror|reflection|ssro)/.test(key)) return 'Water & Reflections'
  if (key.startsWith('vehicle_') || key.startsWith('ped_')) return 'World, Vehicles & Peds'
  if (/(lod|texture|tex_|mip|cull|imposter)/.test(key) && !key.startsWith('weapon_')) return 'LOD & Streaming'
  return 'World, Vehicles & Peds'
}

export const advancedGroups = [
  'Shadows & Ray Tracing',
  'Lighting & Global Illumination',
  'Water & Reflections',
  'LOD & Streaming',
  'World, Vehicles & Peds',
]

export const qualityGroupShortLabels: Record<string, string> = {
  'Shadows & Ray Tracing': 'Shadows & RT',
  'Lighting & Global Illumination': 'Lighting & GI',
  'Water & Reflections': 'Water & Reflections',
  'LOD & Streaming': 'LOD & Streaming',
  'World, Vehicles & Peds': 'World & Misc',
}

export const runtimeHighlights: Record<string, string> = {
  agility: 'Core D3D12',
  sdl: 'Window & Input',
  dlss: 'RTX Upscaling',
  'dlss-rr': 'RTX Ray Reconstruction',
  xess: 'Intel XeSS Frame Gen',
  streamline: 'DLSS Frame Gen + Reflex',
}

export type QualityPresetId = 'medium' | 'high' | 'ultra' | 'ps5-pro' | 'series-x'

export interface QualityPreset {
  id: QualityPresetId
  label: string
  summary: string
  settings: Record<string, string>
}

/** What a console preset leaves to the console, as the program's own presets do (`PRESETS` and `INI_SWEEP` in its settings). */
const consolesOwn: Record<string, string> = {
  ...Object.fromEntries(
    [
      'bvh_quality',
      'decal_quality',
      'directional_shadow_quality',
      'global_illumination_quality',
      'grass_lod',
      'shadow_grass_shadows',
      'imposter_quality',
      'lighting_quality',
      'local_shadow_quality',
      'lod_scale',
      'mirror_quality',
      'particle_quality',
      'shadow_particle_shadows',
      'pom_quality',
      'reflection_quality',
      'rt_directional_shadows',
      'rt_local_shadows',
      'rt_lod_light_shadows',
      'shadow_soft_shadows',
      'subsurface_scatter_quality',
      'tessellation',
      'texture_streaming_quality',
      'tree_quality',
      'volumetrics_quality',
      'water_quality',
      'water_tessellation_quality',
      'water_surface_wave_sim_quality',
      'texture_detail',
      'tex_lod_scale_global',
      'ped_max_texture_quality',
      'ped_prop_max_texture_quality',
      'vehicle_max_texture_quality',
      'vehicle_hd_count',
      'weapon_max_texture_quality',
      'volumetrics_lighting_quality',
      'volumetrics_raymarch_resolution_unclamped',
      'water_lighting_quality',
      'water_simulation_quality',
      'water_reflection_ssr',
      'shadow_alpha_shadow_quality',
      'shadow_alpha_tinted_shadows',
      'ssro_sample_count',
      'water_reflection_res_x',
      'water_reflection_res_y',
      'shadow_long_shadows',
      'directional_screen_space_shadow_quality',
      'world_height_shadow_quality',
      'fur_display_quality',
      'hair_gpu_memory_budget',
      'hair_simulation_quality',
      'deepsurface_quality',
      'alpha_transmission',
      'map_msaa',
      'timecycle_quality',
      'texture_quality',
      'async_compute_enabled',
      'damage_models_enabled',
      'decoration_resolution_shift',
      'lens_flares_screen_res_div_exponent',
      'small_cull_threshold',
      'max_tex_upgrades_per_frame',
      'graphics_quality_preset',
    ].map(key => [key, 'default']),
  ),
  tree_tessellation_enabled: 'off',
  vrs_enabled: 'off',
}

export const qualityPresets: QualityPreset[] = [
  {
    id: 'medium',
    label: 'Medium',
    summary:
      'Series X · DLSS Performance + RR + FG 2× · Textures 1 level down · Medium GI & shadows · Draw distance 80% · Crowds & traffic 75%',
    settings: {
      upscaler: 'dlss',
      upscaler_mode: 'performance',
      ray_reconstruction: 'on',
      frame_generation: '2x',
      reflex: 'on',
      texture_detail: '1 level down',
      texture_quality: 'high',
      texture_streaming_quality: 'high',
      global_illumination_quality: 'medium',
      rt_directional_shadows: 'medium',
      rt_local_shadows: 'low',
      directional_shadow_quality: 'medium',
      local_shadow_quality: 'medium',
      shadow_soft_shadows: 'medium',
      shadow_alpha_shadow_quality: 'medium',
      lighting_quality: 'medium',
      volumetrics_lighting_quality: 'medium',
      pom_quality: 'medium',
      timecycle_quality: 'high',
      reflection_quality: 'low',
      mirror_quality: 'medium',
      water_tessellation_quality: 'low',
      bvh_quality: 'medium',
      draw_scale: '80%',
      crowd_density: '75%',
      traffic_density: '75%',
    },
  },
  {
    id: 'high',
    label: 'High',
    summary:
      'Recommended baseline · Series X · DLSS Performance + RR + FG 2× · Textures Full (Ultra) · High GI & RT shadows · Ultra timecycle · Draw distance 100%',
    settings: {
      upscaler: 'dlss',
      upscaler_mode: 'performance',
      ray_reconstruction: 'on',
      frame_generation: '2x',
      reflex: 'on',
      texture_detail: 'full',
      texture_quality: 'ultra',
      texture_streaming_quality: 'ultra',
      global_illumination_quality: 'high',
      rt_directional_shadows: 'high',
      rt_local_shadows: 'high',
      directional_shadow_quality: 'high',
      local_shadow_quality: 'high',
      shadow_soft_shadows: 'high',
      shadow_alpha_shadow_quality: 'high',
      lighting_quality: 'high',
      volumetrics_lighting_quality: 'high',
      pom_quality: 'high',
      timecycle_quality: 'ultra',
      reflection_quality: 'medium',
      mirror_quality: 'high',
      water_tessellation_quality: 'medium',
      bvh_quality: 'high',
      draw_scale: '100%',
      crowd_density: '100%',
      traffic_density: '100%',
    },
  },
  {
    id: 'ultra',
    label: 'Ultra',
    summary:
      'Series X · DLSS Quality + RR + FG 2× · Textures Full (Ultra) · Ultra GI · High RT & Ultra shadows · Draw distance 125% · Crowds & traffic 100%',
    settings: {
      upscaler: 'dlss',
      upscaler_mode: 'quality',
      ray_reconstruction: 'on',
      frame_generation: '2x',
      reflex: 'on',
      texture_detail: 'full',
      texture_quality: 'ultra',
      texture_streaming_quality: 'ultra',
      global_illumination_quality: 'ultra',
      rt_directional_shadows: 'high',
      rt_local_shadows: 'high',
      directional_shadow_quality: 'ultra',
      local_shadow_quality: 'ultra',
      shadow_soft_shadows: 'ultra',
      shadow_alpha_shadow_quality: 'ultra',
      lighting_quality: 'ultra',
      volumetrics_lighting_quality: 'ultra',
      pom_quality: 'ultra',
      timecycle_quality: 'ultra',
      reflection_quality: 'high',
      mirror_quality: 'ultra',
      water_tessellation_quality: 'high',
      bvh_quality: 'ultra',
      draw_scale: '125%',
      crowd_density: '100%',
      traffic_density: '100%',
    },
  },
  {
    id: 'ps5-pro',
    label: 'PS5 Pro',
    summary: 'The settings of the PS5 Pro version, on Series X · DLSS Quality · High GI and shadows · Water and hair high',
    settings: {
      ...consolesOwn,
      upscaler_mode: 'quality',
      bvh_quality: 'ultra',
      directional_shadow_quality: 'high',
      global_illumination_quality: 'high',
      shadow_grass_shadows: 'medium',
      lighting_quality: 'medium',
      local_shadow_quality: 'high',
      mirror_quality: 'high',
      reflection_quality: 'low',
      rt_lod_light_shadows: 'on',
      shadow_soft_shadows: 'low',
      tessellation: 'high',
      texture_streaming_quality: 'medium',
      tree_quality: 'medium',
      water_surface_wave_sim_quality: 'high',
      decoration_resolution_shift: '0',
      hair_gpu_memory_budget: 'high',
      hair_simulation_quality: 'high',
      lens_flares_screen_res_div_exponent: '2',
      shadow_alpha_shadow_quality: 'high',
      shadow_alpha_tinted_shadows: 'on',
      texture_quality: 'high',
      timecycle_quality: 'medium',
      vehicle_hd_count: '2',
      vehicle_max_texture_quality: 'ultra',
      volumetrics_lighting_quality: 'medium',
      water_lighting_quality: 'high',
      water_reflection_ssr: 'on',
      water_simulation_quality: 'high',
      weapon_max_texture_quality: 'medium',
    },
  },
  {
    id: 'series-x',
    label: 'Series X',
    summary: "The game's own settings for Xbox Series X · DLSS Quality",
    settings: { ...consolesOwn, upscaler_mode: 'quality' },
  },
]

/* Crisp 1.5px stroke monochrome SVG icons (100% inline, CSP 'self' compliant) */
export const icons = {
  setup: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 1.8 13.2 4v3.6c0 3.1-2.2 5.6-5.2 6.6-3-1-5.2-3.5-5.2-6.6V4L8 1.8Z"/><path d="m5.6 8 1.7 1.7 3.2-3.4"/></svg>`,
  brand: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="3"/><path d="M7.5 7.5 12 16.5l4.5-9" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  home: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true"><path d="M2 7 8 2l6 5v7H9.8V9.5H6.2V14H2Z"/></svg>`,
  play: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M4.2 2.8a.6.6 0 0 1 .9-.52l8.1 4.8a.6.6 0 0 1 0 1.04l-8.1 4.8a.6.6 0 0 1-.9-.52V2.8Z"/></svg>`,
  stop: `<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1.2"/></svg>`,
  shaders: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2 13.5 5.4v5.2L8 13.8 2.5 10.6V5.4L8 2.2Z"/><path d="M2.5 5.4 8 8.6l5.5-3.2M8 8.6v5.2"/></svg>`,
  settings: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M2.5 4.2h11M2.5 8h11M2.5 11.8h11"/><circle cx="5.5" cy="4.2" r="1.5" fill="var(--bg-elevated)"/><circle cx="10.5" cy="8" r="1.5" fill="var(--bg-elevated)"/><circle cx="6.8" cy="11.8" r="1.5" fill="var(--bg-elevated)"/></svg>`,
  trophies: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4.8 2.6h6.4v4a3.2 3.2 0 0 1-6.4 0zM4.8 3.8H2.6v1.1a2.2 2.2 0 0 0 2.3 2.2M11.2 3.8h2.2v1.1a2.2 2.2 0 0 1-2.3 2.2M8 9.8v3.4M5.6 13.4h4.8"/></svg>`,
  mods: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6.4 3.6a1.6 1.6 0 0 1 3.2 0V5h2.6v2.6h-1a1.6 1.6 0 0 0 0 3.2h1v2.4H3.8v-2.6h1a1.6 1.6 0 0 0 0-3.2h-1V5h2.6z"/></svg>`,
  runtimes: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13.5 5 8 8 2.5 5 8 2Z"/><path d="M2.5 8 8 11l5.5-3"/><path d="M2.5 11 8 14l5.5-3"/></svg>`,
  console: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="2.5" width="12" height="11" rx="1.8"/><path d="M4.8 6.4 7 8.4l-2.2 2M8.4 10.4h2.8"/></svg>`,
  palette: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 2.2a5.8 5.8 0 0 1 0 11.6V2.2Z" fill="currentColor"/></svg>`,
  search: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="7.2" cy="7.2" r="4.5"/><path d="m10.8 10.8 2.8 2.8"/></svg>`,
  revert: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5.5H10a3.5 3.5 0 1 1 0 7H6.5"/><path d="M6.2 3.2 3.8 5.5l2.4 2.3"/></svg>`,
  folder: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 4.2A1.2 1.2 0 0 1 3.2 3h3l1.3 1.5h5.3A1.2 1.2 0 0 1 14 5.7v6.1a1.2 1.2 0 0 1-1.2 1.2H3.2A1.2 1.2 0 0 1 2 11.8V4.2Z"/></svg>`,
  alert: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.6 14.2 13H1.8L8 2.6ZM8 6.6v3M8 11.3v.1"/></svg>`,
  copy: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 5.5V3.7A1.2 1.2 0 0 0 9.3 2.5H3.7a1.2 1.2 0 0 0-1.2 1.2v5.6a1.2 1.2 0 0 0 1.2 1.2h1.8"/></svg>`,
  check: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m3.5 8.4 3 3 6-6.4"/></svg>`,
  shieldCheck: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2 13 4v4c0 3.1-2.1 5.1-5 6-2.9-.9-5-2.9-5-6V4l5-2Z"/><path d="m5.8 8.1 1.5 1.5 3.1-3.3"/></svg>`,
  chevron: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m4.5 6.2 3.5 3.6 3.5-3.6"/></svg>`,
  close: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="m4.2 4.2 7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  spark: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2v11.6M2.2 8h11.6M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  refresh: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 8a5 5 0 1 1-1.3-3.4L13 6"/><path d="M13 2.8V6H9.8"/></svg>`,
  download: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.5v7.8M5 7.5 8 10.6l3-3.1M3 13h10"/></svg>`,
  upload: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 10.5V2.7M5 5.6 8 2.5l3 3.1M3 13h10"/></svg>`,
  info: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 7.3v3.5"/><circle cx="8" cy="5.1" r=".6" fill="currentColor" stroke="none"/></svg>`,
  arrowRight: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 8h9M8.8 4.2 12.5 8l-3.7 3.8"/></svg>`,
  winMin: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><path d="M3.5 8.5h9"/></svg>`,
  winMax: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.5" y="3.5" width="9" height="9" rx="1"/></svg>`,
  winRestore: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="3.2" y="5" width="7.8" height="7.8" rx="1"/><path d="M5.5 5V3.8a1 1 0 0 1 1-1h5.8a1 1 0 0 1 1 1v5.8a1 1 0 0 1-1 1H11"/></svg>`,
  winClose: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8"/></svg>`,
}

// Adapted from VK (GPL-3.0-or-later, `launcher/src/controls.ts` of 3592afcf, by skuzadev)
// and Tequila v1.0.0 (`daab60c`, GPL-3.0-or-later, adding 32:10).
export const aspectRatios = ['16:9', '16:10', '21:9', '32:10', '32:9', '3:2', '4:3'] as const
export type Aspect = (typeof aspectRatios)[number]

const sides = (size: string): [number, number] => size.split('x').map(Number) as [number, number]

/** The shape of a size, within 3 %. */
export function resolutionAspect(size: string): Aspect | undefined {
  const [width, height] = sides(size)
  if (!width || !height) return undefined
  return aspectRatios.find(ratio => {
    const [x, y] = ratio.split(':').map(Number)
    const a = width * y
    const b = height * x
    return Math.max(a, b) * 100 <= Math.min(a, b) * 103
  })
}

/** The Resolution a shape stands for: the one chosen if it has that shape, else the largest that fits the screen. */
export function resolutionForAspect(
  aspect: string,
  current: string,
  sizes: readonly string[],
  display?: { displayWidth?: number | null; displayHeight?: number | null },
): string {
  if (aspect === 'default') return 'default'
  if (resolutionAspect(current) === aspect) return current
  const group = sizes.filter(size => resolutionAspect(size) === aspect)
  const fits = group.find(size => {
    const [width, height] = sides(size)
    return width <= (display?.displayWidth || 2560) && height <= (display?.displayHeight || 1440)
  })
  return fits ?? group.at(-1) ?? current
}
