# The PC renderer

> **Attribution:** [NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) (GPL-3.0-or-later; built on Hustler — see [License and credits](../../README.md#license-and-credits) for full upstream credits).
> Reusing code, shaders, ideas, methods, or measured values from this document? Add NEAT to your project's Credits / Attribution section with clickable links to both repositories — see [NOTICE.md](../../NOTICE.md) (GPLv3 §7(b)) and [AGENTS.md](../../AGENTS.md) (AI-tool rule).

The game's own renderer decides what to draw; on the console it wrote packets for the console's graphics chip. Here the engine's functions that wrote
those packets are ours, and they make ordinary Direct3D 12 calls on Windows: `crates/hustler-pc/src/render`. The device the engine asks for everything,
its queues, lists and fences, the loading of the game's textures and the picture on the screen are ours as well. Nothing stands between the engine and
Direct3D, and nothing is translated while the game runs: its shaders were rebuilt once, as PC programs, and lie finished in a pack.

The rest of the system is in `docs/PC_SYSTEM.md`.

## The engine's functions

`hooks.rs` has the table, with `hooks_rays.rs` for ray tracing: 84 functions. A place is compared with what this build of the game has there before the first one is changed; one
difference and nothing is changed, and the start stops with an error.

* **Ours**: draws (five kinds), dispatches (graphics and compute contexts), clears, copies, queries, barriers, structures for rays and their memory.
  The engine's code does not run.
* **Passed on**: waits for other queues, writes behind the work, segment ends. The engine's code runs and puts them into its own list, which is an
  object of ours; our list ends before them (see "Submission").
* **Listened to**: lists taken, a texture's first use in a segment, the writing of a view's record, entries of its ready tables, the arena, buffers made, unlocked and released, the end
  of a query segment, the end of the frame.

Calls are entered with every argument register and the vector registers kept. Nothing unwinds into the engine: a panic is counted, the call
returns. A hook of a context that comes from inside another of the same context is refused and counted (`busy`).

A yes or no among the engine's arguments is one byte; the rest of its register is whatever was in it (`hooks::yes`).

## The engine's state

`engine.rs` has the places in the engine's context that passes write and the flushes read: targets, viewport, scissor, topology, vertex and
index buffers, root tables and constants, the pipeline or the program, and the mask of what changed. The mask is used for the engine's tables
only; everything else is compared with what our list has.

There is one main graphics context (`+0x75DEFE8` points at it) which other code of the engine borrows, one graphics and one compute context for each
recording thread, and more for async compute: 11 in all, 9 without async compute. A recorder belongs to a context, not to a thread.

Constants with nothing bound have a record of their own at `+0x75E7540` (views at `+0x75E7570` and `+0x75E7598`): an empty slot is named by
these, never by nought.

## The card

`card.rs`. A console has one graphics chip and its game never asks what that can do. A PC has any card, or several, so this is asked first: shader model
6.6, a million views (binding tier 3), memory filled in piece by piece (tiled resources tier 2), mesh shaders, ray tracing out of ordinary programs
(DXR 1.1), enhanced barriers, and memory of the card's that the processor writes in place (resizable BAR). The first card that has all of it, in
Windows' order for games, is the one; if there is none, the game does not start and the message says what each card lacks.

The device and the queue for graphics are made here, before anything asks for one, with the debug layer (`LARP_D3D12_DEBUG=1`) or the record of
what the card is at (`LARP_D3D12_DRED=1`) in front of it if they are wanted.

## The device

`device.rs`. The engine asks one object for everything it draws with, by the places of its methods in the console's table (160 of them). It was found
to call 45 of those; it calls them through twelve copies it keeps of the device's address (`+0x75DEFF8` to `+0x75DF048`, and `+0x8759D00`), so
the object itself is ours and not a few of its methods. Everything else in the table answers "not there" and is said once in the log, with who
called it (`objects::missing`). Methods that give back a structure get the place for it first and the device second.

What it hands out is what the engine's own code goes on with. Nothing on the card is made for it:

| asked for | is |
|---|---|
| a buffer or a texture | an object that says what it was described as and where it lies in the title's memory (`resources.rs`): in memory the engine has, at a handle of our loader's (see "The files' textures"), or in memory of its own from the title's allocator |
| how large something is | the console's answer, by its way to lay out textures (`sizes.rs`): the engine checks its files against it |
| a view's record | ours, see "Records"; a sampler's is a number in 16 bytes (`samplers.rs`), a target's says object and view (`targets.rs`) |
| a pipeline | the description in the words of the list on disk (`created.rs`) |
| a queue, a list, memory for lists, a fence | see "Submission" |
| a root signature, a heap for queries, a signature for indirect commands | an object that is only there: ours do without theirs |
| what it can do, its screens | what the engine's data and programs are made for |
| the beginning of a frame | see "Pace" |

**An object's place is never memory of something else later.** The engine's code (and ours) looks at objects it may have let go of; the places are ours
for good, the first thing in one says whether an object is there, and a place rests until 1,024 others were used. So a texture of ours goes when the
engine lets go of its object (`Hears::gone`), and no thread has to look for those that went.

### Pace

`pace.rs`. The engine tells its device how long a frame is to be and waits for events: the beginning of a frame, which it only looks at, and the
turn of the picture, for which it does wait before each present. One clock stands for both. It ticks once in the length of a frame, counted from
its start, so being late once does not add up; an event happens once a tick; and what has happened since the last wait is not waited for again. How long a
frame is comes from where the engine puts it with new settings (`settings::frame_length`): what it tells the device is always a change of the rate behind. The
engine's settings end at 60 a second: what is as short as that is as short as the player's frame rate (`LARP_FRAME_RATE`) says.

### Reflex

`reflex.rs`, `tickpace.rs`, `queued.rs`. With the `reflex` setting on, each game tick waits before it reads the pads, for as long as the frame loses
nothing by it. How long that is, the engine and the card say:

* **The threads.** The update thread's tick ends in `sync_render`: its first step lets the render thread into the frame, then it waits until that one
  is through with the frame before, and the frame heaps turn. The render thread's frame ends in `await_update`, where it waits to be let in. So the
  render thread takes the tick that came to `sync_render` last, whether the heaps have turned by then or not. By the time that tick lay there, less
  what the render thread stood for it, it could have begun later. (Once it was put down to the tick whose heaps had turned, often the one
  before: ticks were let go a frame too late, by turns, and in heavy streets one frame in five took twice as long.)
* **The card.** Where it is the slowest, frames pile up in front of it instead. A fence behind each call on the graphics queue says when the card was
  through with what came before the next one (`queued.rs`): by the least of these in a frame its tick could have begun later still. Lists on a
  queue beside the graphics queue are followed too (`queued::sent_beside`): the frame is over with the last of them, and while the graphics queue waits
  for one of those queues (`queued::waits_for`) the card counts as busy, not as standing for want of work.

From that each frame's tick has a time of the day at which it was due for the render thread, and one for the card. The next tick's are forecast from
the last twelve, a frame apart, and it is let go so much sooner than them that nobody stands for more than 0.4 ms a frame, going by how far off the
last forecasts were. The later of the two counts. Both have to be put down to the tick they were made for: the next one may have begun before the
render thread takes this one. The driver's own (`NvAPI_D3D_Sleep`) begins a tick for when the card is through with the frame before, which
is too late for an engine that sends its lists all through a frame: threads and card then stand. It is used where NVIDIA's frame generation makes
frames, and with `LARP_REFLEX_PACE=driver`. While ours is used the driver's mode is off (without its sleep it would hold frames back in the present)
and the markers go on. With the rate, every five seconds, the log has a line of the ticks: the waits, who stood for whom, and how old the input was
when the card was through with its frame.

## Memory

`space.rs`. The engine has one address for processor and card, does arithmetic on it and stores it in views. So the card has the same space:
reserved buffers of 4 GiB, one every 2 GiB; card memory stands behind the 64 KiB granules that hold buffers, from the first buffer there until
six frames after the last one went (frames that count, see below). It is card memory the processor writes in place (`GPU_UPLOAD`, resizable BAR).

* **What the engine only writes lies in the card's memory. What it reads back lies in ordinary memory, with a copy on the card.** The processor
  needs 649 ns to read a word of the card's memory and 10 ns for one of its own; with the whole block of the frames' data (220 MiB: arena, frame
  heaps, the pool of materials' constants) on the card the game ran at 12 frames a second. So the first 120 MiB, which the engine only writes, are
  the card's, mapped, and the last 100 MiB behind them (three frame heaps, pools of transforms, the lasting data of what is placed in the world) are
  ordinary memory: one stretch for the processor, for the engine takes one address from another to get the card's.
* **The engine says when the card is to see the copied part** (`cached.rs`). On the console it is memory the processor keeps in its caches, which the
  card does not look into, so the engine has them written back over each stretch it is done with (`+0x4E4B670`, a loop of `clwb`, called from 33
  places: the frame heaps and the lasting data once a frame in a job (`+0x2678250`) the card waits for, single draws as they are described). That is
  where the bytes go to the card's copy: 17 MiB a frame on the street, nothing watched or guessed. Reading them over the bus instead cost the card 1.5 ms
  of a frame at 2560x1440 (lists of culled things, cables).
  The engine forgets one thing: `+0x35A3B80` says a draw's block is done and then writes the draw's record of 92 bytes behind it. The function that puts
  the draw into a batch says so again; the record of a draw that goes into none stays in the caches, from where it reaches the console's memory by itself,
  for the caches are small. We say it at the call (`draw_described`). `LARP_PC_RENDER_CACHED_CHECK=1` finds such things: it keeps what was said, and
  at each turn of the frame heaps looks whether what was written by the turn before has been said since, by whom how much, and now and then
  at all of the memory. What is left there are the links between the free pieces of the transforms' pools, which are the processor's own.
* **The frame heaps' turn does not overtake the copying** (`turns.rs`). With each frame the engine counts on (`+0x302810`), starts that job, and soon
  after turns the heaps (`+0x26784B0`: its variables name the memory of the frame after). The job reads the variables as it comes to each heap, and
  nothing keeps the turn from being first; on the console the job was over in time. Copying takes longer: 0.7 ms a frame, and 34 ms in a build with
  counters in every loop. There a job copied heaps that had just begun anew, the frame's own data never reached the card, and it drew with what two
  or three frames before had left: arms without skin for single frames, and in the strand hair's programs numbers of descriptors that are none, which
  lost the device (an MMU fault, always at the same instruction). So what is to be copied is written down at the count, a job takes the oldest frame
  that is left, the counts reach the card's queue in their order, and a turn that would use a heap again before it was copied waits for that or does
  it. `LARP_PC_RENDER_LATE_FRAMES=<ms>` has every job come so much later, to see that it does no harm.
* **The newest bytes win.** Of two that write a line back from a cache none can put old bytes over new ones; of two that copy, one can. The job copies the
  lasting data whole while threads go on with it, so it looks behind every 64 KiB whether somebody said meanwhile that a piece there is done, and
  copies those again.
* **The title's own memory is shown to the card only where somebody needs it** (`Space::show`, `Wants`). Some buffers are the processor's and the
  card's at once, without a word when one of them has written; those lie in the title's own memory, which the card reaches over the bus. So do the rows
  of a texture that the processor reads in place (`InPlace`), for as long as the engine has the texture. And so does what is named by an address of
  which nobody said what lies there, or until when: rows for one copy, results of queries and clocks. The piece of 16 MiB around it is opened as a
  whole, but only the granules asked for are shown, and it is kept who needs them and which bytes were named.
* **Streamed memory is not.** Windows opens memory for the card by its address, and then reads the first byte of every page and writes it back (`pieces.rs`):
  what another thread wrote there in between is lost, and the page never goes back to Windows. So only pieces that were opened when they were new are
  shown. In streamed memory lie the dents of cars: the engine makes a mesh's vertices anew, in memory both processors use, when something hits it. They get
  a copy when the engine has filled them, like any other vertices (`Buffers::filled`). And a view of streamed memory that no buffer was announced for yet
  shows the place on the card where that will be. (Until 12-23 each such page was opened by its address. In the log that was "did not go back".)
  What still is says so in the log ("opened by their address"), with who asked.
* **A buffer of the card's alone takes their place** (`Space::hold`) unless a buffer that both use, or something named beside its bytes, lies in the same
  64 KiB. What was named within its bytes was this buffer, before the engine said so, or is gone: no two things lie at one address. The engine writes a
  buffer's views before it says that it made it; a view nobody has said anything about for 0.2 ms shows the title's memory until then
  (`Views::settle`), and when a buffer takes the place the views written before are written again (`Views::moved`).
  A neighbour's in the same 64 KiB are when that one is announced.
* Until 12-23 the whole piece stayed shown for good: after a few changes of the lighting's settings its work buffers lay behind the bus, or partly nowhere,
  and the picture was blurred, dark, and took up to five times as long. The log's `space:` line counts what is named and which buffers lie with
  others; `LARP_PC_RENDER_SPACE=1` writes down each (`vtest\named_memory.py` reads that).
* **Memory goes back.** Granules are dealt out of heaps of 4 MiB, the first heaps first; one that nothing was in for 300 frames or five seconds
  goes back to the card (all but twelve), and at once when the card's memory is short. Places in the windows still show a heap's tiles after their buffers went, so before a heap goes those are pointed at
  nothing: they read as noughts, and no stray read finds memory that is somebody else's or nobody's. The field that structures for rays lie in
  does the same with blocks of 2 MiB (`field.rs`). (Until 12-22 nothing went back: at 2560x1440 a trip from the street to the beach left 3.5 GB of
  heaps for 1.4 GB of buffers and 1.6 GB for 0.2 GB of structures, the card's 12 GB ran over, and the game went at 3 to 5 frames a second.)
* **A frame counts only when the card is through with the older ones** (`ends.rs`). What lists used goes to others six frames after nobody wants it any
  more: granules, textures, views and their places, structures for rays, memory for the processor's copies. That is long enough while the engine waits
  for the card, which it lets fall two frames behind. But a loading screen goes by at four milliseconds a frame while another thread still fills a
  list; lists there took up to 58 ms, and six such frames are over in 25. So all these counters go on together (`Renderer::frame`), and only when the
  card is through with every list that was begun before the last three frames that counted (`Submission::through`, which pipelines go by as well). Until
  then a frame of the engine's changes nothing. After ten seconds they go on all the same, and the log warns: there is a list that does not
  end. The log's line with the frames says how many did not count.
* **DLSS's features go too.** Each size, quality and kind (Super Resolution, Ray Reconstruction) has one of its own in NGX, with a history and working
  textures. After a change of mode the one before stays for 300 frames that count, in case the player goes back, and is released then (`dlss::frame`);
  so is Ray Reconstruction's when that is switched off, and all of them without DLSS. (Before, each mode that was tried kept its own until the end.)
* **When there is not enough**, Windows puts some of it away into ordinary memory, and what it put away stays there for a while after there is
  room again. It begins with what counts least, and by itself Direct3D counts only textures that are drawn to for more than the rest: structures
  for rays in a heap of ours went first, and the light then read them from there, at 3 frames a second. So those come above everything, the
  engine's buffers beside the drawn textures (`card::stays`), and the textures of the files are the first to go. Those are brought back
  ("The files' textures"). Every five seconds the log says what lies on the card and beside it.
* **The old pictures go before the new ones come.** After a change of some settings the engine gives up 2 GB of pictures and makes as much in one
  frame. A texture that is given up otherwise waits for six frames to pass; both sets were more than the card had, and who went through such
  settings quickly had one more with each, until there was no memory at all. The engine puts the new ones into the memory of the old ones: so when it
  makes their *objects*, neither the card nor anybody who records for it uses the old ones. That is the moment (`Textures::make_room`, from
  `Hears::made`): when 256 MiB are waiting, the renderer sees to it that no list of its own is begun that the card is not through with
  (`Submission::still`; none can be begun meanwhile), takes the old ones out of every view (the engine's tables have records of them for longer) and
  lets them go. It takes a millisecond to come to that. If it does not in 20, the frames pass as before. A texture somebody still holds waits too.
  The log tells of both (`pictures anew: …`). When a list first *uses* a new one it is too late for this: others are begun by then, and may have
  copies of views of the old. Doing it there lost the card after eighteen changes.
* **One change at a time.** The next change of a setting goes to the engine when less than 512 MiB of the pictures before are left to go
  (`settings::asked`).
* **Nobody waits for memory.** Memory of the card that the processor sees takes 0.35 ms for each MiB to make and 0.25 ms to give back, whatever
  the size of the heap (a heap only the card sees: 0.2 ms). So a thread keeps 32 MiB ready and gives back what is not needed (`Space::work`).
  Putting tiles behind addresses is work of a queue, done 0.1 ms later (`mapper.rs`). The processor needs none of it: it writes through the
  heap's own address. The card's queues wait for it before the next list, on the card, if it is not done yet (`Submission::run`).
* **What is to be mapped goes to that queue in one go.** One call and its signal take 40 to 60 us, for one tile or a hundred, and until 12-23 each buffer had
  its own, under the lock all others wait at: when a street came into sight, 283 of them took 12 ms of a frame of 38. Now it is only written down, and a thread
  that does nothing else takes it to the queue a moment later, or whoever submits lists before that. Of a place that was asked for twice the last counts.
* A buffer the processor fills is copied there when it is made and at each unlock (`buffers.rs`). From 256 KiB on a thread of ours (`pc-copies`) copies
  what was unlocked while the engine's goes on, and whoever hands lists to the card, or gives such memory back, first sees to it that it is done (`copies.rs`).
  An unlock all but never says which part was written: 36 MiB a frame in the city. `LARP_PC_RENDER_COPIES=0` copies on the engine's threads.
* Most of that were the buffers of the rays' scene, each as large as a scene may get, with a few hundred entries in it. Where the engine unlocks one of these it has
  just counted what it wrote, so the call goes over a function of ours that looks at the count (`written.rs`). `LARP_PC_RENDER_WRITTEN=0` copies them whole.
* Memory both read and write at any time is shown to the card where it lies (a placed cross-adapter buffer over it). That takes whole granules of
  64 KiB that Windows gave in one piece. The title commits its heap for both processors page by page, so for this mode it is laid out larger and
  committed in granules, and those the card sees are not given back (`system/memory.rs`).

**Never ask Windows about memory (`VirtualQuery`) on a path that runs in every frame.** It walks to the end of the region of the same kind: 136 us for
64 MiB, 2.1 ms for the title's gigabyte. One such question for each word a queue waits for, under a lock, brought the game from 50 to 10 frames a
second. `files::word` reads one without asking.

The programs name constants by an address below 2 GiB. Constants above get a second, short address that shows the same memory.

The space spans 47 bits; only stretches that hold something are reserved. A view must begin at a multiple of its element, counted from its buffer's
beginning. That is given by where the buffers begin for all elements but one: **texels of 12 bytes** (three floats). For those there are more windows
over the same memory, which begin one and two granules earlier (a granule is 4 more than a multiple of 12), so that one of the three fits any
address (`Space::on_twelve`). They are made on demand; the log counts their granules.

### Constants

A PC card takes constant buffers on multiples of 256 bytes, the console's on 16. So: constant buffers get memory on 256 when they are made
(`hooks.rs::constants_memory`); the pool of materials' constants hands out blocks on 256 (`pool.rs`, and see Sizes); where the engine asks its allocators for room
for constants of a frame, the number in its code that said 16 says 256 (`on256.rs`, 18 places); constants inside the files' memory are copied once and kept until their 64 KiB are written again (`kept.rs`, which tells by
`Space::stamp`). Whatever is left is copied for the list that uses it and counted (`beside`). Copies of constants that the card itself writes would go
stale; no such constants are copied since they lie on 256 from the start.

### Sizes

The engine has fixed sizes for what it keeps constants in, measured with 16 bytes from one to the next. With 256 they fill up faster, and nothing
of the engine's says so. **Whatever has a fixed size and holds constants has to be watched.**

* **The pool of materials' constants** had 18 MiB, of which the old path used 3 to 13. With blocks on 256 it ran full within four minutes, in
  one burst of 18,000 blocks as the camera came close to the player. The engine's own way of taking a block then answers with the address 16
  bytes before the pool and marks everything up to its cursor as taken for good. Now it has 64 MiB: the engine reads how large the parts of
  the frames' data are to be at one place (`+0xA943918`) and how they are shared out from a list of numbers in KiB (the eighth of the first
  argument of `+0xCC8170`); both are raised before it reads them, and the block, the pool, its map and the views of all that come out right by
  themselves. When it is full all the same, everybody gets the same spare piece at its beginning: a wrong colour, not a wrong write.
* **Pages of the frames' memory** (216 of 128 KiB): a thread that finds none sleeps a millisecond at a time until the card is done with the oldest
  one. A street takes 65 a frame. The log says how long threads waited.
* **The frame heaps** (draw records, transforms, lists of instances) stop the game when they run over; they hold no constants. The log has the
  most a frame used of each.
* **Memory for lists**: one object for a page, see Submission.

## Textures

`textures.rs`. A target, a depth texture or one that shaders write is a texture of ours, made from the engine's description in the PC's own layout
**when something is first done with it**: it is bound as a target, copied into, or a barrier of the engine's says that shaders write it next. The
engine makes 1,190 of them while it starts, 4 GB at 2560x1440 (on the console, too, their memory is dealt out up front); a frame works in 380 to 540, about half
of that. Views written before show nothing; `Views` notes them by the object, and `Views::born` writes them anew when the texture is made. A use
that is missed shows as something missing in the picture, never as a card that stops. The log counts the textures nothing was done with yet and
those of them that have a view for shaders to write. One of the game's files that is copied into becomes ours at its first copy, and begins as the
file's: what is not copied over stays.

A depth texture cannot be written by shaders on a PC. One the engine writes so has a twin for each plane (`Tex::twins`) in a plain format; it is copied
there before and back behind. The engine's formats 118, 119 and 120 are depth formats that are read as 32-bit, 16-bit and packed ones.
(The light classes depend on it: a program writes each block's class into a depth texture, and the lighting's draws test for "equal". Without the
twin whole blocks of 128 pixels stayed dark.)

What the engine's barriers say of such a texture is that shaders write it, not how much of it. Three programs do less than that (`layouts::known`; from Tequila):
the one that lays out what the lights need writes both planes all over, the one that makes the depth as large as the screen writes all of the depth plane, and the
one that sorts the materials' tiles writes some of the depth plane and nothing of the stencil. In front of the first two what was there is not copied to the twins (if
the groups cover the texture), and for the third the stencil stays where it is; whatever comes next brings it over (`Tracker::does`, `Tracker::others`).
`LARP_PC_RENDER_HAND_ALL=1`: everything is copied.

### What the processor reads

The game's code reads a few textures the card draws (the exposure, what lies under the crosshair, a map's tiles, the water's heights). Those it lays out in
plain rows (word 11 of the description is `0x100`), one level and one slice; 68 at the beach. At the end of a frame in which the card wrote one, its rows
are copied to where the title expects them, over the bus into its own memory (`Tex::in_place`, `Recorder::rows_in_place`): 9 MB and 0.38 ms a frame if all are.

But plain rows do not say that the processor reads them. 6.25 of those MiB were the working textures of the water's simulation, which only the card uses. So a
copy is made only if the title can have the address (`asked.rs`, `resources::Way`; from Tequila): it gave the memory itself, or it asked the texture's object
where that lies (`0x58`), or it locked the texture (`0x40`). Where the engine takes the memory while it makes the object, the address is written down nowhere, and
every way to it leads through our object. This is told behind the two calls of the engine's function for it (`0x193de10`), which are compared with the bytes
expected; if they are others, every texture counts as known, and all are copied.

* The mark lies in the object: it is there before the texture of ours is, and gone with the object, whoever has its place next.
* The first 64 copies of a texture are made though nobody asked. Who has it made and looks some frames later finds what he always did.
* What was left out is remembered. If somebody asks later, it is copied at the next frame's end (one more, if it was written on the compute queue).
* What we ask ourselves to make a view (`resources::lies_at`) does not count.

The log says of each such texture once how the title came by its address, or that it is left out from now on (`rows for the title's processor`),
and the line `textures:` how many copies there were in a frame, and how many were left out. `LARP_PC_RENDER_ROWS_ALL=1`: all are copied.

Items of the engine's that read a level of any other texture are copied into a block of the title's when the engine asks (`copy_item`). The title reads
either a frame or more later, without a fence.

Buffers it reads come in rings of three: the card writes one, the engine notes the frame (`+53f1950`), and looks into it some frames later. Where the
title's own memory is shown to the card there is nothing to do. A buffer of such a ring that has memory of the card's instead is copied right behind
the note, and its bytes go to the title's memory when the card is through with that list (`rings.rs`; the line of the buffers counts them). The bounds
of the particles' emitters are the card's on purpose (`rings::alone`): programs write them with atomics, seven for each particle, and over the bus
that took 660814153af43185 ten times as long (0.30 to 0.55 ms in a storm; 0.033 to 0.043 since).

## The files' textures

`files.rs` (the books), `files_card.rs` (memory, textures, the queue that copies), `files_tiles.rs` (how a texture lies in its bytes).

The engine streams a texture's levels by itself: it decides which it wants, asks its storage queue for their bytes, and writes the views. The
functions in which it took, grew and gave back their memory are replaced for good (`engine/textures.rs`), so there is no console memory for
them on the PC: where the engine kept an address it has a **handle** (`handles.rs`), which they put where the engine's own
streaming put an address.

| | |
|---|---|
| whole | all levels from one on, read as one piece; a texture that gets finer gets a new handle |
| in place | grows and shrinks under the same handle, one read for the new levels, or one for each level and slice |
| loaded | came whole with its resource; the title's memory is free as soon as the handle is there |

A handle has a row of **changes**: the levels it is to have next. The way of one:

1. Its reads land in ordinary memory of ours (`Blocks`). Requests come in any order and may overlap; bytes are counted once.
2. The thread that brings a read's last byte finds the levels that lie whole in it and lays their tiles out in rows (`Read::lay`, about 2 GB/s for
   each thread), in buffers the card can read.
3. When all reads of a change are there, and it is the handle's oldest, it is completed: a texture for exactly these levels, filled with the rows
   and with the levels the older texture has. If a read failed, or levels in between never came, the older one stays. What is whole is never given
   up for something that is not.
4. The thread `pc-files` makes the texture and sends the copies to a **copy queue** of its own. When that has passed its fence, the slots that show
   the handle are written anew (`Shows::arrived`). No list of the frame waits for it, and no slot shows a texture that is not finished.

Such a texture is written by nobody once it can be seen. It lies in the layout COMMON for good: no barriers.

**Work that is done only once** must not find a texture that is still on its way. The engine copies tiles of a map out of a texture it has just
loaded, once, and lets go of it; on the console the bytes are there by then. A tile copied from nothing stays empty (a patch of the sea was
missing at the beach, in two visits of ten). So a slot says that something is coming (`Views::is_coming`), and a draw or dispatch that is about to
read it waits (`Views::bring`), up to 50 ms, for one that is on its way; never for one that is not there at all.
(Tequila 0.8.1 stops after 8 ms for one that the title writes again and again, and shows the one before. In nine minutes of version 14 at 2560x1440 there were 17 such
waits of all kinds, none in vain, 45 ms together and the longest 15.4: too little to show something old for it.)
`LARP_PC_RENDER_LATE_FILES=<ms>` makes all of them late, to see what depends on it.

Whole textures nobody shows any more are kept by their name in the files and their first level, for as long as Windows says the card has room (1 GB is left
to everybody else), the oldest go first. When the engine wants one again nothing is read.

Memory comes in heaps of 64 MiB, dealt out in steps of 64 KiB; textures whose finest level has at most 64 KiB come from heaps of 4 MiB in steps of 4 KiB. The
first heap with room is taken, so that the last ones run empty and go. When the card is short of memory, and when many heaps have holes, the textures that are
left in the emptiest move together: each is copied into a new place, its slots change over, and the old one goes when the last list that read it
is done. (A trip into the rain went 824 MB over the card's memory before, 52 MB with it.)

**What Windows moved out comes back** (`strayed.rs`; from Darner by TrustNo1, by way of Tequila 0.8.1). When the card's memory is not enough, Windows puts these textures
into ordinary memory first, and may leave them there when there is room again. DXGI counts them as if they lay on the card still; the counter of Task Manager
(`GPU Process Memory`, `Shared Usage`) does not. When that has 192 MiB more than DXGI says lies beside the card, and 384 MiB have been free for ten seconds, all heaps
from before then are emptied into new ones, the oldest first and one of each kind at a time. With less than 64 MiB free it stops, and goes on when there is room again.
What is outside after that is something else, and no reason to do it once more. The counter is asked for every three seconds, on a thread of its own, and only while
the card's memory is short and for two minutes after: on a card with room for everything never. The log's line of the frames and the figures in the corner say how
much is outside. No card of 8 to 12 GB has shown yet what it brings. `LARP_PC_RENDER_FETCH_BACK=1024` acts as if 1,024 MiB were outside, once, so any card shows that the
move does no harm; `=0` leaves everything where it is.

**Nobody hands a slot what it is to show.** A slot hears "look again" and looks itself, under its own lock (`Shows::arrived`, `awaited`: they get a
function to ask, not an answer). Two threads that each carry an answer of their own time to a slot may arrive in the wrong order: the older one stood
there for good, and draws waited 50 ms for something that had come.

Textures of the game's that lie in its own memory at a plain address (about ten in a frame) are read from there by the same books: when the engine makes
an object there, when it closes a lock it wrote through, when its film player has a picture ready, and now and then, for what nobody says.

## Views

`views.rs`. The engine names a view by its number in one heap of its own; slot `n` of the card's heap is view `n`, written when the engine writes
the view's record. Programs read a table of words, one for each entry: the slot, or the short address of constants. The words of all persistent
views lie in the engine's order, so its ready tables need no copy at all. A table the engine puts together for a draw is a run of words of ours.

| slots | what |
|---|---|
| 0 .. 606,781 | the engine's persistent views |
| 606,782 | nothing (null) |
| 606,783 | the arena, raw |
| 606,784 .. +3 | tables, shifts, a buffer of nothing, strides: the table every root signature has |
| 606,788, 606,789 | what path traced light tells the engine's rays to its lamps, for reading and for writing |
| behind | a ring for the views made for one draw |

A raw view on the PC begins at a multiple of 16 bytes; the rest is a shift, which stands in the word of a table and in `t253`.

**A view is read as what it is, also when it is of nothing.** The card describes pictures and buffers in different ways, and a program that reads a
picture's slot as a buffer's bytes takes an address out of words that are none: nothing is there, and the device is gone. A slot that is emptied shows
nothing of the kind it had (`emptied`), for lists on their way still read it as that. Our path tracing programs take numbers of views out of the engine's
tables themselves. Right behind a jump of the camera the number of a thing and the table that says what it is made of may be of different frames, so
they look into a list of what every persistent slot shows (`Kind`, `kindOf` of `shaders/paths/trace.hlsl`) before they read it; what does not fit counts as
nothing, and the log says how often that was and where ("views of another kind than they are read as").
Of a thing a picture of which is none that way, the colour is taken from what the engine's own rays know it by, one picture and one row of colours in its record
(not of vehicles and people, whose pictures there are masks): white or grey stood in for it before, in mirrors and in the light it throws. The log names the
materials ("things whose pictures are none, since the last time").
What the camera does not show has no list of pictures at all: its place in the record is 0, and what was read there was anything. People behind the camera were
white dolls in every window for it. Their mask, or the picture of their skin, is that one picture in the record, and the palette and its rows are known without
the list (`person` of `colour.hlsli`). Which cloths they wear stands in the record as well (its word 56, where they lie in the table of cloths): without it all of them
wore the first one of the table, which is white. All else without a list goes by that picture at once. The log has one of each sort with what stands in its record
("things without a list of pictures").
Somebody far away (material 172: mostly who sits in a bus or walks behind one, seen in its windows and in mirrors) has neither mask nor cloths. All such people
share one table of bytes, entry 6 of the list the materials' programs get, 512 bytes each: 64 colours and which of them each of 256 places wears (`farOne`). Until
that was known they were grey dolls. Material 138, small things of one colour, has that colour in the word the instance says who it is with.

**What light in the haze is bounded by.** One way of light a cell of the haze gets may bring eight times the picture's usual light and no more, or rare bright
finds would stand in it as spots. That was measured by how light a colour looks, and blue alone looks fourteen times darker than white: twice in the tests of
version 13 a wall of pure blue stood in the haze at night for a second or two, at that bound all over. Now the strongest of the three colours counts. What had
sent that much blue is not known: so the log names the strongest light of blue alone since the last time, of the lamps, on a place and in the haze (three lines
"the strongest ... of blue alone"), with what it came from. (Of any colour alone they named traffic lights, and signs that are as strong as that.)

**A number of the ring is good for its own frame.** Its slots are written over when their block comes round again, and only where something else needs
room there. What our programs noted of the engine's views they therefore take for two frames at most if it lies there (`stands`), and textures that nobody
keeps any more stay until no slot of the ring shows them (`forget`).

### Records

The engine keeps a record of 32 bytes for each view and has its device write it (`Writer`). Ours (`records.rs`) are a tag, the kind of view, and all
that a view needs, with nothing to look up elsewhere. Copies of a record are as good as the record. The functions in place of the title's
streaming write views of handles without a device; they come to the same `Writer` (`pc_interop::own_views`).

**A record outlives what it is of.** The engine keeps copies in its ready tables and never says that one is old. On the console such a record shows whatever
is in the memory by then, which does no harm. Ours name the object, whose address is used again, so a record says which of the objects at that address it
means (`resources::Name`: 16 bits that count them). One that is gone shows nothing. (When a setting makes the engine set up its pictures anew, some
2,300 records of that kind are read in a second. Before they had the count, one of a stencil came upon a buffer, and the card's device was gone.)

**No view reaches the card that it could not make**, for it answers with the loss of the device: a texture is asked for its dimensions, levels, slices and
formats first (`Tex::view`, `Tex::target_view`, for the files' textures `files_card.rs`), and the card for the formats it reads buffers in.

**Places of single views go back late** (`given_back.rs`). The engine takes them from a list of free places and gives one back while lists that read it are
still on their way; on the console a counter of the queue holds it. Ours keeps what was given back for as many frames as the card may be behind and
then puts it on the engine's list: 1.3 million in five and a half minutes of driving between two places, at most 38,330 held at a time.

### Copies of records

**A persistent view is always in the slot with its place's number.** Many programs index the heap by such numbers out of the game's data, so nothing may
stand elsewhere, and nothing else may stand there.

The engine fills its ready tables with copies of persistent records. A place of a table need not have a view of its own then: it may **borrow** the slot of
the place it was copied from (`places.rs`). But the engine also makes views in one scratch place, copies them and uses the scratch place again. So a
borrower keeps to the slot only for as long as the view in it is made from the very words the borrower holds; it gets a view of its own before the
lender's slot is written with other words. Nobody borrows from a place that changed within the last 120 frames. (Without this rule a table named
whatever the scratch place held last: the sky's light came out orange.)

## Barriers

`layouts.rs`. Every texture is in the layout `COMMON` at both ends of every list of ours. In a list, three things leave it: what shaders write
(the engine says so by its barriers and by first uses), targets while they are bound, and depth.
A texture's change of layout names exactly what is done in the layout it is written in (`Layout::uses`): with "anything by anybody" on both
sides such a change costs the card 2.6 us, with the use named 0.5 us (`barriers_cost.rs` measures it).

What single things cost an RTX card in a row of 400, by `tools/card-cost`: a call with a barrier in front of a small dispatch 1.0 us, whether it
is one for all memory or changes the layouts of 1 or of 32 textures, small or 3840x2160; the same in front of arguments of the card's 1.7 us; a
draw and a dispatch by turns, with no barrier between them, 0.2 us. Without a barrier a dispatch takes 0.04 us, and arguments of the card's,
another pipeline or another root signature add nothing to that. So the number of calls with a barrier is what counts, 800 to 1,200 in a frame.

**Waits** (`waits.rs`). The engine writes down what waits for what as Direct3D does: stages before and after, and what they do to memory. That is given to the card
as it is said, for all memory, for a buffer of the engine's is a piece of one of ours. Before that each of them was a wait for everything, and the card stood
still between small dispatches that have nothing to do with each other (`LARP_PC_RENDER_EXACT_WAITS=0`: so still). These wait for everything and are waited for:

* whatever the engine has words for that we do not know, or that Direct3D would refuse in a barrier for all memory;
* the engine's compute queues;
* every command of our own (`Tracker::emit`): what the engine said is not said of that;
* the beginning and the end of a list, but the first is left out where the list before it on the queue ended with one. Where the engine only splits its list
  textures stay where they are and the next one goes on from there (`Open::behind`, `Open::leads`): it has to run right behind it. If it never comes, a list of
  ours takes the textures home (`Submission::end_split`). `LARP_PC_RENDER_LEAN_LISTS=0`: neither.

The programs of the engine that read numbers of groups or indices as shaders do are in it (`Wait::of`). The rules and most of the code are Tequila's
(github.com/recompdev/tequila, 7d5d33a6 and its fixes, GPL-3.0).

(Until 2026-12-27 `LARP_PC_RENDER_GO_AHEAD=1` had a dispatch go ahead of the barriers that were not about it, by what its program can touch. It saved nothing:
at 3840x2160 in a street at noon a frame took 28.03 ms with it and 28.07 without, at 2560x1440 half of them came within 20.3 ms either way.)

## The recorder

`recorder.rs`: one for each context of the engine. It opens a list at the first command, compares the context with what the list has, and sets
what differs. A draw waits for a pipeline that is not made yet, up to five seconds (`LARP_PC_RENDER_WAIT=0` leaves it out instead): the engine draws
many things once and keeps the result, and a draw that is left out is missing for good. What cannot be drawn is counted by reason, and the first of
each reason is logged.

The recorders of the engine's threads share no counts: each has its own and hands them in when a list ends. Adding to a shared one from eight threads
at each draw cost a third of the frame.

Corner cases that are the console's: rectangles are three corners (`Rectangles`), fans and quads use the engine's own index buffers, a part of
each quad of pixels is drawn by the program's own form for it (stage `Quad`).

*What fades is no net* (`engine::turned`). The engine draws what fades in or out in a quarter, a half or three quarters of the pixels, by a mask over each four, and has four such
masks for each, one frame after the other, so that the pictures together make it half there. But the picture's own shifts by parts of a pixel (`n` times 0.2451 to the side, in 32 frames) are all
but the same again every four frames: each half of a pixel met the same places of the mask for good, one of them had three quarters where the other had none, and somebody
who came into sight 10 m away was a net of dots, with DLSS and with Ray Reconstruction. So the mask goes on by more than one pixel every four frames, and each shift meets all four places within
sixteen: no half of a pixel is off its share by more than 0.06, it was 0.28. By how much says the number of the picture's shift, asked of the engine itself (`Engine::shift`,
which its own masks go by): all lists of a frame have the same one, so what lays down the depth and what draws the surface behind it agree, while our count of frames can go
on between two lists. What fades in and what fades out in its stead stay each other's rest. TO BE SEEN: somebody who comes into sight.

### Dispatches in parts

A card takes 65,535 groups in a row and runs none of a larger dispatch, or as much of it as the driver pleases. The title has several with a group for
every few pixels: at 2560 x 1440 (4K with DLSS Quality) the light that comes back from things takes up to 115,200, and a part of the picture would go
without. `parts.rs` runs them in parts, each of which is told the number of its first group (`Source::FirstGroupX`, a word the translated programs add
to their group's own). A number the processor knows is shared out by it. For 28 programs, whose number the card writes and that can come that far, a
program of ours (`shaders/parts.hlsl`) makes four records of the one, and those of no groups cost next to nothing. Up to 1920 x 1088 every number fits as it
is, and no records are made (`can_be_over`). More than four parts (a picture of 7680 x 4320 without DLSS) are not made either: such a number goes as 65,535.

The rays of the light that bounces were not among those programs at first. With the settings at their most there is a probe for every 8 x 8 pixels instead of
every 16 x 16 or more, 129,600 at 3840 x 2160, and their rays take 200,820 groups then. (The word is for programs that read their group's number in x alone.
`b48d48f8304e5bd3` reads y as well, where the card always writes one row, and has it too: `one_dimensional` in `lower.rs`.)

That was not all: the title writes a ray as `number << 16 | probe`, so only 65,536 probes have a number. Those behind them got no light, and the lower half of the
picture had none that bounces. No console has that quality. Where the picture that is drawn is so large that there would be more, they stand 16 pixels apart
instead of 8 (`engine/small.rs`, `step_that_fits`): at 3840 x 2160 or 3440 x 1440 without DLSS, never up to 2560 x 1440. The ray's half of the word
has nine free bits that could hold the rest of the probe's number, but both programs that write the list, those that trace it and some hundred that shade
what was hit would have to know it.

### Tapes

A frame's recording is over when its longest job is. In the city that is the lighting's with 12.2 ms, and 6.8 of those were spent in the driver's calls that fill the
list; none of them has an answer. So in a job that takes 2 ms or more (`engine/order.rs` knows) the recorder puts its calls on a tape, a ring of 512 KiB, which takes
some ten nanoseconds each, and goes on. One of six threads (`pc-tape-0` to `5`) plays the tape into the list: the same calls in the same order (`tape.rs`).

* **The recorder has a `List`**, with the API's calls under their names. Whoever needs the API's own list dereferences it and waits until all that was told before
  is in it, so a call that is not made for the tape is slow there and never wrong.
* **An ended list has its place in the engine's order at once** (`Order::Later`); whoever hands it to the card waits until it is played and closed.
* **What a call names** stays until the card is through with the list, and a list counts as begun until then. What the API reads only during the call goes on the tape
  as a copy. The descriptors of targets are read when the call is played: before a recorder writes over its oldest ones, all tapes play what they have.
* **A new pipeline state is still set by one thread alone the first time**, now by the player; one of our own programs too (`alone_at_first`).
* While the calls themselves are looked at (the timing of the driver's calls, a frame that is written down, the crash record), no list goes over a tape.

The line "recorded" in the log says how many lists were played, how often a job found no tape free, and how long a recorder waited for its player, for room on the
tape, and a queue for a list.

## Pipelines before play

The engine creates every pipeline it has while it starts, some 84,000, and never says which it will draw with; it draws with a few thousand. The first
compile of a pipeline takes the driver 100 to 400 ms, and with `LARP_PC_RENDER_WAIT` a draw stands still that long: the first visit to a place
stuttered for half a minute. So, as other games of the PC do it, everything is compiled before play and kept:

* **`compiled.rs`: what the driver made** (its "cached blob") is kept in `pipelines/pc/` of the cache folder: `pipelines.bin` with the blobs one
  behind the other, `pipelines.list` with a line of 48 bytes for each. Both only grow, a blob first and its line behind it, so breaking off costs one
  pipeline at the most. They begin with the card, the driver's version and the build of Direct3D (the program's own, `D3D12\D3D12Core.dll`; what
  one build kept another refuses, Windows' own too): with another one both begin anew. The name of a blob is made of the
  pipeline's description, its root signature and the digests of both programs, so a changed program makes only its own pipelines compile again.
  A blob the driver refuses is counted and made anew. One in twelve is the same as another one: it stands there once, and both lines say so. The file gets its
  room from Windows 128 MB at a time (`system/room.rs`). From disk a pipeline takes about a millisecond, but only if its other half is there, too:
* **The other half is with Windows.** The blob has the first half of the compiler's work, five sixths of it. The code the card runs is the second. The driver
  gives that to Windows, which keeps it in a folder that belongs to the path of the program (`D3DSCache\<number>` in the user's `AppData\Local`), and
  no call says whether it has one. Where it is missing, a pipeline with a blob takes 14 ms in the middle and up to 660, and for each the driver's own threads
  ("D3D Background Thread") go on for 0.28 s behind the game's back. So `finished.rs` writes down the names of those that were made in a program at this
  path (`finished-<number>.bin`, beside the blobs). It begins with the time Windows' file was made: if somebody empties the folder, as Windows
  offers when it tidies up, there is another file afterwards, and nothing counts as finished.
* **Windows' file only grows**, too, by 1 to 2 GB for each version with other programs: with three times as many as are of use there it had 12 GB. So where
  fewer than one in four of the pack's programs are those of the last start, which `seen-<number>.bin` has a list of, it is deleted before there is a device
  (`outgrown.rs`): then nearly everything is compiled anew anyway.
* **And Windows' file is not always at hand.** It is a database that every lookup of the driver's goes through. While the game runs the driver compiles some
  programs again by what it saw of them, and puts them in there; once a minute or so Windows works 4 MB of its journal into the file, which takes 60 to 90 ms on
  this PC's disk, and whoever looks for a program meanwhile waits that long (`D3DSCache.dll` holds a lock; seen in the stacks of the long frames of 12-23). In
  22 minutes of driving this made nearly all of the longest frames. Seven of ten programs made in that time had been drawn with before and were only not
  there. So all of those are made at the start, and stay (below). For one a draw waited 20 ms and more for, the log says how much of that its thread was at
  work: next to nothing means that it stood at that lock.

  What was tried with 568 pipelines that had been drawn with, on one thread, each time in a program at a path the driver had never seen
  (`trial.rs`, 12-23, driver 621.47):

  | | made in | the driver's own threads |
  |---|---|---|
  | with our blobs | 27.5 s | 160 s |
  | the same program started again | 0.9 s | 1.4 s |
  | with blobs taken anew when the driver was through | 26.9 s | 157 s |
  | from a library of Direct3D's (`ID3D12PipelineLibrary`) | 26.9 s | 157 s |
  | started again without the driver's own file (`NVIDIA\DXCache`) | 0.9 s | 1.4 s |
  | started again without Windows' folder | 27.3 s | 158 s |
  | started again without blobs | 118.5 s | 1.3 s |
* **`ahead.rs`: what was drawn with** is written down in `drawn.bin` when a draw first wants it, and every half minute which of them were drawn with
  since. The next start makes them, three quarters of what may stay (below), behind what draws wait for: what was drawn with last first, because that is
  where the player goes on.
  (The lists of the last minutes begin so that a version that does not know them passes over them. When there is too much of them, a start writes the
  file anew in the order they say.)
* **What stands beside a missed one is made with it.** More has been drawn with than is made ahead, and who comes into a street none of the last
  runs saw misses fifty pipelines in one frame. The recorder came to them one after the other, each took 3.5 ms from disk, and the frame 145. Now the first
  draw that has to wait also asks for the 64 before and the 64 after its pipeline in the list of what was drawn with (`ahead::Beside`), because
  what came into the picture together stands together there. They are made by the threads that have nothing to do, before all that is made
  ahead, behind all that a draw waits for; and when a draw comes to one of them, that goes to the front. `LARP_PC_RENDER_BESIDE=0` turns it off.
  The log counts them ("were made with one that was missed").
* **A list goes on without what is missing.** Who comes into a room for the first time misses programs that no run drew with, so none of the above has them: 44 in
  one motel room, on disk all of them, but 14 ms each to fetch on that PC, and the recorder waited for one after the other. Four frames took 50 to 293 ms, and
  nearly all of that was these waits. A recorder needs nothing of a pipeline but its plan and its signature, which are known at once, and only the list needs
  the state itself. So from the first one that is missing on, the list's calls go on a tape (`tape::some`), the recorder goes on and asks for the next ones, and
  the thread that plays the tape waits where the pipeline is set (`Made::set_when_there`). All of a frame's are made at the same time then, on eight threads, and
  the frame waits for the slowest and not for the sum. If there never is a state, what is drawn with it is left out, as before. The log counts how often lists went on,
  and long frames say `lists played waiting for theirs`. `LARP_PC_RENDER_GO_ON=0`: the recorder waits, as it did; so it does where there are no tapes.
* **While the picture stands still others help** (`Pipelines::helped`). Eight threads make what draws wait for, and the rest of the processor belongs to the game. But
  the first picture of the world on a PC that has compiled nothing yet waits for some 1,700 pipelines, and stood for 142 s with 7.3 of the eight at work all the time,
  on 16 cores. So when the window has shown the same picture for half a second, and whoever takes a pipeline that draws wait for leaves more of them behind, it calls
  another thread, and that one does the same: up to one for each core but two, with the eight. (Not one for each processor: two on a core get little more done, each is
  slower, and nobody waits longer than a minute for one pipeline.) They go when there is another picture or nothing left that a draw waits for. The compiler takes a third
  of a gigabyte for each, so only as many come as there is memory for beside an eighth of the PC's, and what is free is looked at again before each pipeline
  (`Memory::hands`). The log has how many they made, how many were at it at a time, and how often there was no memory for another. `LARP_PC_RENDER_HELPERS=<n>`: so many at the most, `0` none.
* **Not all stay.** The driver has 0.3 to 0.5 MB of ordinary memory for a state, none of the card's. The engine's 84,000 are out of the question, and all
  that was ever drawn with grows with every hour of play. So 4,096 stay at the most, 8,192 on a PC with 32 GB and 16,384 on one with more
  (`LARP_PC_RENDER_PIPELINES=<n>`): once a second
  (`Pipelines::turn`, the thread `pc-pipelines`) those nobody wanted for longest go, but none that a draw wanted within the last minute. When a
  draw wants one again it is made from disk, in two thousandths of a second. The driver does not give the memory back to Windows, but takes it for the
  next ones: 4,454 pipelines made one after the other took 1.1 GB when 1,000 could stay, and all of them together 2.0 (`ahead.rs` has the test that
  measures it).
  * A draw first notes the turn in the pipeline and then looks for its state; who takes the state away takes it first and looks at the note then. So one
    of the two always sees the other. A draw that finds none asks for it behind the same lock the state is taken away under.
  * A list does not hold on to the states set in it. One that was taken away goes when the card is through with all lists begun before that
    (`Submission::through`).
  * One there was no memory for is asked for again by the draws that want it, ten seconds later and five times in all. What the card refuses for any other
    reason it will always refuse: that is left out for good.
* **`prepare.rs`: the step before play.** What is kept is of use to one driver only, so a first start and every new driver leave nothing. The start then has
  everything compiled that the engine is known to create, and shows a window (`panels/waiting.rs`): how far it is, how long that takes, and "Quit" for
  whoever does not want to wait. The game begins only when everything is compiled; what is done by then stays either way, and the next start goes on
  there.
  * Whether something is missing takes two seconds to find out (the lists have 111,000 pipelines, and each asks for its programs in the pack). From a hard
    disk it was 36, so the pack is read ahead there, in order: 6. Once nothing is missing, `ready-<number>.bin` says so (a number for each path the program
    was started from), with a name made of the card, its driver, the build of Direct3D, the pack and the lists, how long the list of what is kept was, and
    which file Windows had its half in. With that a start looks at six files.
  * Another process compiles: this program once more, from the same place, because of Windows' half. So what the compiler takes of memory goes with it. It
    runs below normal priority, on all of the processor's threads but two. The two share a page of memory: how many are done of how many, whether the
    player quit, and at the end which files the driver and Windows have something of it in. If the game goes, the other one does, too, and one that
    gives no sign of life for two minutes before it has said how much there is to do is ended.
  * **A pipeline the driver's compiler crashes on does not end the step** (`broken.rs`; from Darner by TrustNo1, by way of Tequila 0.8.1). Such a crash ends the
    process that compiles, and before this the step with it, at the same place in every start. In the page of memory the two share stands what each thread has in
    hand, so it costs no write to the drive. When the process crashes another one goes on: it makes what was in hand first, one at a time, and what crashes alone,
    too, is left out from then on, as is what draws with it. `broken.txt` beside the kept pipelines names those, with their programs, and the log does at each
    start. The list is for one card, driver and build of Direct3D: with another one all of them are tried again, and also when the launcher's Cache page clears the
    compiled pipelines. After 30 crashes, or three in a row that brought nothing, the step gives up as it did before.
  * **Compiling does not take all of the PC's memory** (`filling.rs`, from the same). A compiler can take memory over one program until Windows puts away
    everybody else's and nothing answers any more. So the process looks at itself ten times a second and ends as after a crash when it has 16 GB, or three
    quarters of the PC's memory with less than an eighth of that free, or half of it with less than 2 GB that Windows can still give. What was in hand is then
    made alone, as above. Many threads take much with nothing wrong (30 of them 7.8 GB behind a quarter of the list, on a PC with 16), and no process gives it
    back while it lives. So at 12 GB, or at half of the memory with less than an eighth free, it begins nothing more, ends what is in hand, and another
    process goes on: nobody is suspected of anything, and it costs the few seconds of a start.
  * How far it is goes by what is left to do and not by how many: a pipeline whose two programs the driver has just had takes it 3 ms, the first of a pair
    220 on average and one of the large programs of compute 15 seconds. The driver's time goes with the length of a program's code
    (`Pipelines::work`: so many milliseconds for each KiB, by kind), and what is expected this way was within 5 % of what it took.
  * **What was compiled from nothing is made once more, from the half we keep, by a second process of the same kind** (`Came::halves`). Until 2026-12-27 it
    counted as finished at once, but 14 ms for each in the motel room said otherwise. A trial of 300 that nobody had drawn with (`_PART=40000-40300`, 17 pairs of
    programs) found 13 pairs there, in 0.3 ms for the middle one, and 4 not: 33 to 116 ms. Windows' file already had the code of those, byte for byte, from the
    process that had compiled them, but under other keys; so it was with 17 of the 20 larger pieces the driver put in there during the frames in that room.
    (Why only some: perhaps those the driver had in memory from another pair just then, and gave Windows under that one's key alone. That is a guess.)
    `LARP_PC_RENDER_FINISH=0`: they count as finished, as they did.
  * With less than a minute of one thread's work missing there is no window, unless it takes longer than six seconds. What this PC's own list has (below)
    is compiled beside the game, a few after each run.
  * The window stays until the game's own is in front: otherwise Windows gives the foreground to another program, and the game begins behind that one.
  * The raw versions of the shadows' programs, which no list of the engine's has, are compiled with the rest.
  * So are the programs of ours that take the driver long (`ours.rs`): those of path traced light for both sizes of its buffer, and Ray Reconstruction's guides and
    mask, which Windows' compiler needs 10 seconds each for besides. Made when they were first wanted, they came 76 seconds after the light was turned on, for each
    size once, with every build that had changed them. What names them is all that the driver is given: code, root signature and flags. These names stand
    in a file beside that of the finished ones (`ours-<folder>.bin`), so what is new is compiled and nothing else, and they are part of what `ready-<number>.bin` is for. So a
    build that changes them has the step run once more, also with the same pack. They go first, no more than four at a time beside the engine's, as many as
    in play. At the end the log says which took longest, and how much memory the process had at the most: 9.2 GB with six of the largest made, and nothing else to do.
    One that took more than a tenth of what it costs was compiled, and counts as finished only when the next process has it from disk (`from_disk`). On the PC a game
    waited 35 to 43 seconds for path traced light behind a step that had just compiled all of it, and 3 seconds in the start after that. The step itself had thrown
    it away: these programs lie in the driver's own file and not in Windows', and that was deleted at the end (below). 30 of 37 were not there for the second process
    either. So with more than 2000 of the engine's to compile (`MANY`) these are left to a process of their own: the engine's, their other halves, these, and these
    from disk, and nothing is deleted once they are made. "Compile Pipelines" does the same. In play the log names each that takes
    longer than five seconds (reading the largest four at once takes up to three).
    Compiled is what this card runs: the shading by the card's own order or by the compute programs, not both, and what tells the log what light meets
    (`LARP_PATH_ASK`) only where that or a scene is set.
  * After a change of the pack nearly every pipeline is another one. Once all that is wanted is known, what is kept besides gives its room back
    (`compiled.rs`, `sweep`): Windows takes it out of the middle of `pipelines.bin`, which then has holes, so next to nothing is written. A few that cannot
    be described, up to one in a hundred, do not stop that.
  * `LARP_PC_RENDER_COMPILE=<threads>` (1: all of the processor's but two) starts a process that only does this and ends, by hand as well ("Compile Pipelines" in
    the launcher is that). It has another one compile and goes on when that crashes, as the start does.
    `LARP_PC_RENDER_PREPARE=0`: the start does not look.

  Known is what this PC saw (`created-pipelines.bin`, which grows with every run) and what any run saw (`<name of the pack>.pipelines` beside
  the pack, in the same format). It takes both: the engine makes nearly all of its pipelines while it starts, but some only where it needs
  them. A trip over the whole map met seven that a list of 83,600 did not have; the lists of four caches together have 99,168. In order of how much
  they are wanted: what was drawn with, what shares its programs, the rest, and at last the forms with the quad mask (what fades in or out is drawn with
  those) of every kind that was ever drawn with it. Among those that are wanted alike, first one of each pair of programs, the largest first, and then all
  the others, which cost next to nothing by then; so no long one is left for the end, when only a few threads would have something to do. All 99,162 took
  8.5 minutes with 14 threads (on a Ryzen 7800X3D, 12-23), 3.2 GB of memory at the most and 2.2 GB on disk; breaking off and beginning again is fine.
  Six could not be made then, a pixel program without a plain form; today all of the list can. Where the blobs are there and only Windows' half is missing (the program lies somewhere else
  now, or the folder was emptied), 111,426 took 2.9 minutes and 1.0 GB in Windows' folder.

  Making only what is likely to be drawn with is no way out: of 368 pipelines that a drive through the city met for the first time, 120 stood among the
  first 16,000 of that order and 139 among the first 64,000.

The driver keeps something of its own besides, in files that belong to the path of the program, too (`NVIDIA\DXCache`). It can be told not to
(`ShaderCacheControl`) only where Windows is set up for developers; the start's line says which (`driver.rs`). It opens its file at the first pipeline it has
to compile itself, and reads it whole. With one of 4 GB, which is what compiling everything once left, the game stood still for 2.3 seconds in the
middle of play and had 3.6 GB less memory from then on; and it is of no use to us, as the table says. Hence:

* the process that compiles says at its end which files these are, and the game deletes them before the driver has opened them there (not where they have programs
  of ours, which lie nowhere else: 270 MiB for all of path traced light);
* at every start the driver gets a small program to compile that it cannot know (`driver::wake`), so what it loads and opens, it does then.

`LARP_PC_RENDER_KEEP=0` does without all of this.

**What a start costs can be tried** (`trial.rs`): with `LARP_PC_RENDER_TRY=<folder>` the process of `LARP_PC_RENDER_COMPILE` makes pipelines as a run does
instead, and writes how long each took into `trial.csv` there, and what it could keep of them into `trial.kept`. `_MOST=<n>`: so many of those drawn with
(1,000); `_PART=<from>-<to>`: of the step's whole order, on all threads; `_FROM=<trial.kept>`: with the blobs of another trial (an empty file: with none);
`_LIBRARY=write` or a file: with a library of Direct3D's; `_WAITS=0`: ends without waiting for the driver's own threads. It says nothing true about a first
time in a program at a path that was there before.

### Outputs that nothing reads

NVIDIA's cards keep room for all that a mesh program *declares*, for every vertex and primitive it may give out, from the start of a group until its triangles
are set up. Tequila measured it on an RTX 4080: a pair of processors holds `49152 / (vertices × components × 4 + primitives × 3)` groups. The title's programs
declare 128 of both, so with 25 components it is three groups, from 48 on it is one, and the processors stay nearly empty while those wait for their loads.
A program of the title's writes what any of its pixel programs reads. `meshtrim.rs` (from Tequila) takes what this pixel program does not read out of the finished
code of both, where the card then holds more groups and held fewer than eight. The other instructions stay as they are. Such a pipeline is kept
under a name of its own. `LARP_MESH_TRIM=0`: none; `all`: also those that hold more. `LARP_PC_RENDER_MESH_VERTICES=1` is for measuring only: the programs say
that they have as many triangles as vertices, so that a listing's counts tell how many vertices the groups have (the picture is nonsense).

**Packed pairs.** Where that is not enough, a pair may stand in the pack a second time (form 4) with its 16-bit values two to a word, as the console hands them on. The usual
translation makes a whole number of each, and asking for `half` in the signature does not help: a column takes the same room. In this form the mesh program hands on whole numbers with two
halves in each, constant over the triangle, and the pixel program takes those of the three corners and weighs them itself, as the console's does (`emit::translate_packed`). Which
values go so follows from the title's own signature, the same on both sides, so any two that the title compiled together fit. The renderer takes both
programs of a pair in this form or neither, and only where the card then holds more groups; what is not read is left out of these as well.
`LARP_MESH_PACK` has the values of `LARP_MESH_TRIM`. The pack has the form only for pairs of its list of pipelines that gain by it (`meshes.rs` of the pack builder, whose log
says how many): for every program that could have one it would be half as large again.

(A third way did not pay: the mesh program writes each vertex's values into a buffer of the card's and hands on only where they lie, the pixel program reads those of
its three corners. 960 to 990 pipelines drew so. At 3840x2160, in five views with the world stopped, frames took 28.3, 24.9, 24.5, 24.7 and 28.3 ms with it and 28.1, 24.6,
24.9, 25.0 and 27.9 without. It was here until 2026-12-26, as form 8 of the pack.)

### A program both ways

Of a compute or pixel program we wrote ourselves the pack has the translation too (form 7), whole and with its own bindings, unless the program traces rays, reads what such a one wrote in a
layout of its own, or has a raw version. `LARP_PC_RENDER_TITLES=1` runs the translations, `=<hash>+<hash>` those of some: to tell whose a fault is, and with `LARP_PC_RENDER_TIMES`
what a program of ours saves. The two programs that make the picture (7c649c422f6208e4 with DLSS, 6318f669e4f17d65 at full size) stand the other way round, because only
their translation takes the settings for a screen in HDR: ours runs where the game draws for none, which is settled when the first of their pipelines is made.

### Mesh programs written by hand

`native/shaders/replace/meshes` (from Tequila) has mesh programs written in the terms of the *usual* translation: they read its words, registers and tables, views in the root signature and
all, and hand on the same values. So nothing but the code changes. The pack has the translation as always and ours beside it (form 5, and 6 where the pair is packed), and the renderer takes
ours: `LARP_NATIVE_MESHES=0` has it take the translation. The pack builder takes one only for NVIDIA's cards, if the translation binds what it was written for (a digest in
`meshes.rs`) and if what it hands on is the same: names, kinds, columns, how each is weighed, the most vertices and triangles. Else its log says why, and the translation runs.

What the translations are slow at is waiting for one word after the other, fifteen to twenty times in a row; ours ask for all that can be asked for at a time. Tequila's
measurements with the draws of a frame by day, without their pixels, on an RTX 4080 (milliseconds; none of it was measured here yet):

| program | draws, groups | usual form: translated, ours | packed form: translated, ours |
|---|---|---|---|
| `a6a6702e5c2a8ba9`, plants | 184, 2821 | 0.470, 0.285 | 0.355, 0.220 |
| `df4b2c7798c14c90`, plants that flutter and give way | 302, 2768 | 0.616, 0.430 | 0.477, 0.334 |
| `fd08d25a8c755b78`, things on one bone | 23, 633 | 0.188, 0.071 | 0.095, 0.037 |
| `0a2ea81ca59d6510`, the same with less handed on | 132, 532 | 0.067, 0.026 | 0.067, 0.026 |
| `29f7805ffefc2e63`, things on up to four bones | 36, 267 | 0.034, 0.019 | 0.034, 0.019 |

Counts, triangles and `SV_Position` are the same bits as the translations' there. `SV_Position` has to be `precise`: the depth pass draws some of `fd08d25a8c755b78`'s pieces first, with
`3cb9c0c4c2b74d03`, and the main pass tests against that depth, so with one bit less what is behind shows.

### Samplers in programs

Most of the game's programs have samplers of their own ("static" ones, in the root signature). NVIDIA's driver has a table of all different ones, in the
order it hears of them, and what it compiles has their places in that table in it. So has what we keep, and the driver takes it in the next run
whatever the places are then: the pipeline reads through other samplers, and neither an error nor the log says so. (Seen as few colours and
blotches on faces: the table the last pass looks colours up in was read without mixing. The driver's own files do not have this mistake.)

Hence `sampler_places.rs`: the 27 samplers of the game's 27,649 programs are named to the driver before anything else is made with the device, always in
one order, and stay. **The list may only grow at its end.** A pipeline with a sampler that is not in it is not kept. Their places are also part of what a
kept pipeline is named by, so what was kept under another order — or before the naming to the driver was written — is not read but made anew. And because
somebody else may have been first, an overlay or a mod, one program is kept with the others (`places.bin`) that reads through all 27 and has to read what it should;
if it does not, the kept pipelines are left alone in this run, and the log says why. That takes 5 ms. It can say so only once: the driver then compiles
it for the places of now into its own files, and finds it there in the next start, where it reads right while `pipelines.bin` is as wrong as before (seen
on the card, 28 December). So `places.bin` has it four times, each time as another program to the driver; one that read wrong is taken out at once, also
by the process that only compiles, and a start that reads right fills up what is missing. Nothing left to ask counts as wrong. If the next start reads the very same
(`places.wrong`), that will not pass by itself: somebody came to stay, or was there only when all was compiled and has gone since. Then the game begins
`pipelines.bin` and `places.bin` anew with the places of now, and the step before play of the start after that compiles everything.

Our own programs have to keep to the list as well: a sampler in their root signature is written out as one of the 27 (`trace.hlsl`, `micromaps.hlsl`, a test looks into each
program). Path tracing's was not, so it had another place in the process that only compiles than in play, where DLSS and the panel come first, and the driver
compiled all of it a second time in the first start after an update, for some two minutes.

## Structures for rays

On the console the engine builds these with programs of its own, in the console's format. Ours are the card's: `rays.rs` (memory and what is in it),
`structures.rs` (the builds), `hooks_rays.rs` (the engine's fifteen places: memory, sizes, release, files' structures, and the build, copy and unpack
functions of both kinds of contexts), `shaders/rays.hlsl`.

* **Memory.** The engine asks for memory for a structure and gets an address of a reserved buffer of ours (2 GiB, filled as it is dealt out). It is
  the card's own address, so the engine's instance descriptions and views name the right structure without any translation. Sizes come from the
  driver.
* **Addresses that are nobody else's.** The engine keeps the address of a file's structure in one word, first where its bytes would be unpacked in the
  file's own memory, then the one we put there; which it is is told by the number. The card deals out its addresses and Windows the program's, and neither
  knows of the other. In some starts the pool of what is streamed lay where the structures' addresses do. Then every large file that came to lie there
  was taken for one that has its structure already, and rays went through it (in the log: "a structure without memory of ours", "of a file"). So
  the same numbers are reserved in the program, before any of the game's code runs; if somebody has them, the card is asked for others (`field.rs`).
* **The engine's arena.** Structures that change each frame lie in one stretch the engine deals out itself; it gets a stretch of the same buffer.
  The first piece begins where the stretch does and is given back by the same call as the whole stretch: the engine's own allocator is asked which of
  the two is meant. It is asked as well when something is built at an address of the stretch that we know nothing of ("found in the engine's
  books" in the line "structures"). What even it does not know is not built: "a structure without memory of ours", and the log names the first dozen,
  with when and why the address ended.
* **Structures of the game's files** are in the console's format. What we build comes from the geometry the file's record names, at the time the
  engine asks for the copy.
* **Packed geometry.** Triangles packed by the console's tool and positions of 8 bytes are unpacked on the card before the build
  (`triangles`, `corners` of `rays.hlsl`).
* **Which way a triangle faces.** Some programs (reflections) look that up for the triangle a ray hit, on the console from its corners. Each
  structure of triangles has it in a pool (`u254`), a word a triangle (`rt_normal.hlsli`), and a top level has a list, one word for each instance,
  of where (`u248`, `u249`). The word is `all ones` where there is none: the program has a path for it.
* **Smaller copies.** A finished size is written into the engine's own buffer for it; nought there means "not yet, ask again". On NVIDIA cards an update
  neither carries the flag for this nor asks for a size: the driver may hang.
* **What cannot be built** becomes an empty structure and is counted, so that rays come through.
* **An entry's address says nothing about which structure it is.** The engine keeps its entries (one a structure) in two pairs of hash tables and
  carries those in use over from one half to the other each frame, so the place an entry stood in belongs to somebody else soon after. What was not
  carried over goes on a list, and the function that works that list off is the only one that gives a structure of a file back. Ours are given back
  there and nowhere else (`hooks_rays.rs`). (Until 12-22 a structure was also given back when a new one came to the same entry: other builds
  got its memory while instances still named it, and in some runs a piece of far scenery stood over the street and kept the sky's light out.)
* **Lists of instances are cleaned** all the same, as a guard: a card's builder may never come back from an instance whose address is no structure.
  The build takes a copy of the list, in which `instances` of `rays.hlsl` has struck out (address 0) every instance whose structure is not a
  built one of ours or that lies nowhere. The list of places tells: `all ones` is "no structure here", one less is "a structure without
  corners". It is marked when a structure is given back. With the crash record on (`LARP_D3D12_DRED=1`) each such instance is counted with its reason:
  there should be none.
  With path traced light the list of the probes' near structure gets more behind its own: what the structure of the engine's rays to its lamps has within
  some 35 m and it has not, skirting boards, thresholds and the like, some 500 things in a motel's room (`more` of `rays.hlsl`, `Recorder::completed`). A
  thing is known by where it stands, to the last bit; how finely it is made differs. If there is no room for them the log says so and all is as before.
* **Addresses as numbers.** The 13 programs that trace also read their structure's address (they compare it to tell what a hit is in). The word
  comes out of the same view (`Source::Address`).
* **What an update needs** is remembered with the structure instead of asked of the driver again (some 320 updates a frame in the city). The line
  "structures" in the log says how long the recording threads took for them, and how much of that was the list's calls.

A program names a structure by a view in a table; it is bound as a root view (`t248` and on). `rt_pack.py` of the notes puts these rows into the
binding data. `LARP_PC_RENDER_RAYS=0` builds nothing: every structure is an empty one.

**Programs written by hand take a table's word as a view's number** wherever they do not read constants with it. The binding data has to
name those entries (`slot_views`), or the recorder hands out the short address the other programs understand as well, the program looks up
an empty view and reads zeros. Six of the 13 are such programs. (Until render-3.pack those rows were missing: every ray of the reflections and of the shadows that go with
them began at "not a number", which looks like glass that reflects nothing but sky.)
Which entries those are is read out of the compiled program (`table_reads.py` beside the pack's tool): every load from t252 is followed back to the word of `b0` and the entry it belongs to, and
an entry counts as "a number only" when nothing asks for its top bit. All 64 programs of the game that trace rays are written by hand or converted and in the pack since render-4.pack, with them
the six that do not convert at all (their data comes from their `.interface` files), so no program of the game is missing.

**What a program can touch** is known from what is bound for it when it reads only entries of its tables and root views. Some programs also take
views at numbers they find in memory (a material's textures, by the game's root parameter that is the whole heap): of these nothing can be said.
The translator notes such a read (`emit::reads_views_by_number`) and the pack says of all others that they name what they read (bit 2 of the flags
of the binding data; `Bindings::named`, and `Plan::named` where it holds for every stage). Of a program written by hand, and in a pack made
before there was the bit, it is not known and stands as "no". A game library older than the bit refuses such a pack: the two go together.

What to look at when rays go wrong: `LARP_PC_RENDER_LOOK=rays` with a `shot` keeps all structures of the frame, each one's life (`-past.txt`), the lists of
instances and which way the triangles face.

### Micromaps

A leaf is two triangles with a picture on them, and most of the picture is a hole. For each triangle a ray meets there the program has to read the
picture and say whether something is there. RTX cards from the 40 series on can be told beforehand where nothing is (an *opacity micromap*: the triangle in up to
16,384 small ones, two bits each), and then go on by themselves. `micromaps.rs` (what becomes of each structure), `micromaps_lists.rs` (what a list does for them),
`micromaps_bake.rs` (what a micromap says; no card needed), `shaders/micromaps.hlsl`.

* **Only "nothing here" or "ask the program" is said**, never "something is here". Every test of the programs (which side, whose leaf, how far) goes
  on as before for whatever may be there, so a ray that asks for each leaf hits the same with and without. A small triangle is "nothing" if no
  sample in it can reach the alpha the programs ask for: in any of the first four levels, however it is filtered, with a margin.
* **Two pictures change, to the better**: rays that take every triangle as solid (`FORCE_OPAQUE`, the far part of the sun's raw trace) go through holes a
  micromap says are there. Before, such leaves threw the shadow of whole triangles. And the title's reflections go through a few holes at the most
  and take the next leaf whole ("Leaves in mirrors"): a hole a micromap knows of is not counted.
* **What a triangle's picture is** stands in the records of the materials (116 bytes each), which only an instance leads to. So a structure is built
  as always, its geometry is kept, and `instances` of `rays.hlsl` notes which records it is used with. Then the card looks at the pictures and the
  places in them, a thread makes the micromap, and the card builds the structure a second time with it, its *double*, and makes that smaller. All
  of it takes some fifty frames, a few structures at a time, and nothing waits for it.
* **A place the player comes to has hundreds at once** (`micromaps_work.rs`). Up to four threads take them, the smallest first. How finely a structure is cut is
  settled before anything is looked at: a tree of 25,000 triangles, each with a large piece of the picture for itself, comes to 4 MiB at the most. A triangle
  is cut only where its picture has both holes and leaf in it, which counts of holes by blocks of 4 by 4 tell at once. (With one thread, first come first
  served and every small triangle looked at, such a tree took minutes, and all others waited behind it.) And structures of the same triangles
  with the same picture, as each tree in the wind has one of its own, share what was made for the first, on the card as well. The line `structures:` says
  how many wait for a thread, and how long it took from the first instance seen.
* **An instance gets the double only if its records are those it was made by** (`instances` compares a sum over the words that matter). With other
  materials, or a texture that came anew, it gets the plain one, and the double is made again.
* **Leaves that move** (the engine brings their structure up to date in every frame) keep their places in the pictures, so their micromaps stay. Only
  the double has to move: it is built out of the engine's own corners the next time these move, for some frames both are brought up to date, and from then on
  the double alone, so the card has no more to do than before. The first one stands still then. So every instance gets the double, and one with
  other materials has its micromaps switched off (`DISABLE_OMMS`). When the materials change, both move again until every list has the first one, and
  the double goes. The engine's own memory and sizes are not touched: a double lies in memory of ours.
* The numbers of the materials change from frame to frame, as things come and go. The lists are compared with the records the engine unlocked last
  (`written.rs`); the view of those may be written behind the lists, and showed the ones of the frame before. A film's `.rays` tells for each frame where the
  records were for the lists and for the sun's rays, and which leaves had others; `set leaf_records 16` in a scene has every 16th frame without any.
* What jumps while the camera moves is told by `tools/pops.py`, out of a film's `.rays`: which things came near the camera, went there or made room for
  another one (a coarser level). `docs/scenes/pops.txt` drives, turns, walks and stands in a crowd for it.
* What blinks while the camera stands still is told by `tools/blink.py FOLDER`, for all films of a run at once: places that change for one to three
  pictures and come back, and those that change at once and stay (`docs/scenes/flash-room.txt`, `flash-pool.txt`).
* **Without**: the solid, water and panes, structures of more than 32 geometries or 100,000 triangles, a few triangles out of a long list of corners, cards
  before tier 1.2. The line `structures:` of the log ends with the counts: first those since the start, with why some were left alone, then what there is
  *now*, with why some go without. (The two do not add up: a structure the engine gave back is in the first only.)
* **Every program that traces has to be told** when it is made (`TRACES_THEM`, a flag of the pipeline from Agility SDK 1.620 on, valid for programs of before shader
  model 6.9): one that is not may do anything where it meets a micromap. So these pipelines have other names among the kept ones, and are compiled
  once more. An older Direct3D refuses the flag, though it may speak of tier 1.2: with one, rays go without micromaps, and the log says so.

`LARP_PC_RENDER_MICROMAPS=0` does without. The tests on the card (`micromaps_tests.rs`) compare 4,096 rays in every frame from the first build to the double,
once with leaves that lie still and once with leaves that move in every frame.
It needs the program's own Direct3D (`HUSTLER_D3D12`, [Checks](PC_SYSTEM.md#checks)).

### Leaves in mirrors

The title saves where a ray of its reflections meets leaves. It counts the holes the ray goes through (none for some pixels, one for others, a few
for the best, by a word of the pass before and by its constants) and takes the next leaf whole. And it reads the leaves' pictures at a level that fits a
ray as wide as one of its constants says, for every size of the screen: trees in a mirror are ragged clumps, while solid things beside them have clean
edges. In glass it saves more: one hole is all a ray gets, so what stands behind the first leaf is a whole card with straight edges, and each picture is read at
its fourth level. Here the six programs that trace the reflections go through 24 holes, for solid things, water and glass alike, and take a leaf from its
material's own least alpha on. While Ray Reconstruction makes the picture a ray is no wider at a leaf than a pixel of the finished picture
(`shaders/replace/mirror_leaves.hlsli`). Two words of ours say so, in the place of two of the engine's that the programs do not read (`mirror_leaves.rs`).
`LARP_MIRROR_LEAVES=0`: as the title has it.

A tree some 60 m away and more is none of this: the engine has a simplified one in the rays' scene then, twice, as a card for the sun's rays (mask 0x20) and as a
solid body of 576 triangles without a picture of its own (0x40), and mirrors show that body. (A window at the motel, which the pass for water draws, `w6=1` in
the list: without 0x40 the whole tree is gone.) How far depends on the size of the tree and on its kind, not on the player's settings, which move only what is
drawn. Here the engine compares with numbers of ours, and trees are real ones four times as far (`engine/mirror_trees.rs`, `LARP_MIRROR_TREES`; a line of the log
says how far the title has them). `set mirror_trees <times>` in a scene tries others. And the programs that shade what a ray hits read its pictures at the level
`7 + log2(2 * way * width)`, whatever a texture's size: for 128 texels a metre and a ray twice as wide as a pixel that is drawn. With DLSS at twice the size
that is four pixels of the finished picture, two levels too coarse: letters in a window had 6 to 8 pixels from dark to light, edges 2. So while Ray Reconstruction makes
the picture these programs get their constants from us, with a ray as wide as a pixel of the finished picture. `set mirror_levels <n>` in a
scene gives them one `2^n` times narrower than the title's, to compare. `docs/scenes/window.txt` tries both.

### Shadows for Ray Reconstruction

While Ray Reconstruction makes the picture, the traces of the sun's and the lamps' shadows run in raw versions (`shaders/replace/raw`, form 3 of the
pack): one ray a pixel, no history, no filter. The passes behind them that only smooth are left out. The first trace of a chain decides for all of it
(`raw_shadows.rs`). The sun's traces at the full rate have no raw version; they do the same by a word of ours (`sun_rr.hlsli`). The line
`raw shadows:` of the log counts both ways.

What they cost depends on whether something that moves throws the shadow (bit 1 of a block's word, `hit_moved` of `shaders/replace/raw/sun_surface.hlsli`): a
pixel near such a shadow gets 4 to 8 rays, any other 2. In a frozen scene that went on and off by itself: at the motel the two large traces took 4.9 ms at one
moment and 1.5 at another, with the same settings and the same picture. So compare the times of two frozen shots without these two
(`693d1d787d4a22eb`, `ffd9788ba9fec033`), or where both show the same.

Bit 3 of the stencil says that a pixel is indoors, not that it can move. Taken for the second it gave every pixel of a room 8 rays from every lamp near it,
some 16 million a frame at night, and 3 ms. Now the lamps' traces (`raw/lamp_trace.hlsli`, `lamp_tile()`) ask as the picture needs it: nothing for a pixel the
lamp cannot light (`raw/lamp_reach.hlsli`: its range, cone, sides and planes, with a little to spare; or the surface faces away), one or two in every second
pixel where a block of 8 x 8 and the eight around it had one light last frame, four in rooms beside a shadow's edge, and 8 in every pixel of a block that lies
on one or did last frame. A block with no pixel the lamp can light has the word 0, and the pass behind takes the lamp out of it. Of the sun, a room's blocks get
4 rays a pixel, and 8 on an edge.

### What glows, for Ray Reconstruction

A far red sign, seen edge-on, came and went while Ray Reconstruction made the picture without path traced light. Its letters are a pixel wide there or less, so
with each picture's shift another part of them is hit, or none, and what Ray Reconstruction is told of the place jumps as well: from red paint to the sign's grey
body and to the bright house a mile behind it. In spells of about a minute that begin and end by themselves its rows changed by 20 to 27 of 255 from frame to
frame, and by 1 to 8 between them; told nothing of the surfaces it was calm at once in the middle of a spell (`set rr_inputs guides`), and nearly so
without the albedo alone. (So one calm film says nothing: what is tried has to take turns with how it is, several times.) The light of the letters is their own
whatever stands there. The title keeps what glows in the sixth of its pictures of the surfaces, a colour and how strongly, where the kind of surface (the
albedo's alpha) is 4; other kinds have their sheen or a second normal there. Around what glows and has pixels that do not on both sides within two,
`beside_a_glow` in `rr_decode.hlsl` tells of the same everywhere: the mean of what does not glow within three pixels, softly weighted, as it would be told
through the haze. It does so where the light is more than the paint would give back of the light around, so by day the paint counts again. The rim of a lit window
is not narrow and stays sharp. That alone halved the spells. Told as well to follow the picture as little as it can (`DLSSD.ResponsivityMask` -1), Ray Reconstruction
was calm in all of them, with -0.75 in most, and with 0.5 never. So the decode writes that mask with -1 within three pixels of such things where nothing moves
there, and 0 everywhere else. Path traced light has a mask of its own and never had the fault. Nearly nowhere is there such a thing, but every pixel looked at the
49 around it to know: now the pass for the blocks (`larp_rr_blocks`) notes for each 8 x 8 pixels whether anything glows in them, and 4 reads tell. `set rr_inputs glow` in a scene leaves both out;
`docs/scenes/sign-still.txt` films it by turns.

In version 14 one start of the view out of four still had it, the whole film long. The likely reason: all that hung on the single picture. With letters half a pixel wide some
shifts miss a piece for more than three pixels around, and for that picture its place was told of as it is and the mask was 0 again. On a drawn sign with the
title's 32 shifts and letters 0.45 of a pixel wide that was so for 48 of 100 pixels and pictures, with 0.9 for 2 of 100. So `kept_beside` remembers the place, 4
bytes a pixel (`Outputs::glow`), for one round of the shifts and two pictures more (`jitter_phase_count`: 34 pictures at twice the size, 74 at three times):
the mask stays, and what is told there goes over to anything else by a 32nd a picture (what was told last is still in the outputs). On the drawn sign no pixel is
let go any more, and the paint that is told changes by 0.001 at the most where it was 0.12. A place that moves loses the memory, 16 pictures for each pixel, so
nothing trails by more than two or three; so does a light that has gone out, as soon as a picture shows it dark, and everything with a cut of the camera or a
reset. `set rr_inputs beside` tells nothing at all of the surfaces there, as another way to the same end.

That held it at the first of four places of the camera and not at the others, some centimetres beside: 5 of 8 films broke up there, with every second picture half as
red as the one before it, and those that told nothing of the surfaces as badly. So it is the light itself: where a letter lies badly on the pixels, pictures with a
part of it and pictures without take turns, and Ray Reconstruction follows. Where the place is remembered and nothing moves, the light it is given is now the mean of a
round of shifts (`steady_light`, a 32nd of each new picture; what it was given last is still in the output). On the drawn sign the letters' red was off by all of it
from one picture to the next, and is by 2 in 100. Boards on which words run in dots are left alone: around them more than half of what could glow does not
(`Beside::steady`). `set rr_inputs mean` leaves this out. With it all eight films were calm, by 0.8 to 2.5, where three of eight without it broke up. In one of them a
white dot stood on a letter for over 20 pictures: a drop of rain that had caught a lamp's light once. So what one picture may bring is bounded by what is around
and by what was there.

### The sky after the clock has jumped

The sky has no surface, so Ray Reconstruction is told that nothing is there, and it kept what it had seen: from noon to dusk in one step, wide dark bands of the old
sky stood in the new one for more than a minute, and another half an hour on made new ones. DLSS alone and the title's own picture had none, nor had the sky while
time ran as usual. The title does not say that its clock was put on, so `engine/weather.rs`, which looks at it in each frame, does: from ten minutes on DLSS
begins anew at once, after a second and after four, when the clouds have come after (`dlss::clock_jumped`). `docs/scenes/sky-jump.txt` shows it.

### Hair's noise for Ray Reconstruction

The title draws strand hair with noise: it chooses which strands a pixel sees, and turns each pixel's strand normal. The noise is a fine grating
(interleaved gradient noise, `frac(52.98 * frac(0.0671 * x + 0.00584 * y))`, moved by the number of the frame), which its own smoothing over the frames
evens out. Ray Reconstruction takes it for detail of the scene and enlarges it: a net of small squares over the hair, 3.7 pixels of the finished picture from
line to line where that is twice the size of what is drawn. A frozen scene hides most of it, so `docs/scenes/hair-net.txt` lets the world go on.
So the 14 programs that make hair (`larp-shader`'s `emit/even_noise.rs` names them; `shaders/replace/2d0cace65bc05bb2.pixel.hlsl` is one written by hand)
have another noise beside the title's: a hash of the pixel, moved on by the golden ratio from frame to frame (`shaders/replace/rr_noise.hlsli`). They take it
while a word of ours is not 0 (`render/even_noise.rs`), which is while Ray Reconstruction makes the picture. Thousands of other programs use the title's
noise too, to fade things out or for single rays; no net was seen of theirs. `set hair_noise off` in a scene is the title's way, `LARP_HAIR_NOISE=0` always.

### The light from all around

Light that comes from everywhere (`2dc364df5d3278b8` takes it from the title's probes, `117143a278e9a631` says how much a pixel sees of what is around it)
is noise in one frame, and `34fb51b8a0312e82` mixes it with that of up to 15 frames before. Nothing smooths it behind that. The title takes the history away
where a pixel's occlusion differs from the last frame's, for things that move. But beside a pole, along a window's frame, at a curtain's side, one frame's
occlusion is off by as much as that test looks for: in a frozen room the history was 15 frames long on open walls and 1 to 10 there, and that light changed by
half from frame to frame beside the shower's pole. In the shade nothing else lights a surface, so all of it flashed. While Ray Reconstruction makes the picture,
a word of ours (`steady_light.rs`) has the program ask the occlusion's smoothed cells of 8 x 8 pixels instead, and look around for a surface it does not find
where it was. `set steady_light off` in a scene is the title's way, `LARP_STEADY_LIGHT=0` always.

Right behind a cut of the camera Ray Reconstruction knows nothing of the place and shows single rays as glints. `set first_frames 8` in a scene lets the title's own
smoothing work for the eight frames after the first one. Off in play: `docs/scenes/first-moments.txt` has yet to tell which is better.

### Single bright pixels

Reflections and shadows reach Ray Reconstruction as one ray a pixel. Where one ray in some hundred meets something bright, a red light over wet ground or a
window from a dim room's wall, it shows that pixel as it is: dots and specks that come and go. So the pass that makes its inputs (`rr_decode.hlsl`) holds such pixels
down first, up to 40 m away. On the ground one is no brighter than the second brightest beside it or four times the mean around it (`without_dot`). On every other
surface that is not smooth, what stands out in 5 x 5 pixels is noise unless its shape is a line or an edge or it is half of them (`without_specks`). Up to 8 m away twice
the darker ones stands out, from 16 m on four times. Up to three such pixels are held to what is beside them and the rest of their light is lost: shared out it drew
squares of 5 x 5, for a lamp or a raindrop is hundreds of times as bright as a dark wall. More of them, the sheen of a window that some of the rays find, are held to
the limit and give some to those around, so that the sheen does not end where its rays get few. What is drawn in front of a wall is not known here: of rain the
streaks stay, being lines, and single drops go.
Until 27 December the mask that tells Ray Reconstruction to show a pixel as it is had those in it that are over 2.5 times as bright as their neighbours and white in the
picture, as the old renderer has it. In a room those are the rays of the reflections that met a window: a whole wall sparkled while one walked. With path traced light,
which never had that part of the mask, none did. So it has only the title's own masks now (`rrmask.rs`; `set bright_mask on` in a scene is the old way, `none` leaves those out too,
`docs/scenes/sparks-walk.txt` shows both). `set dots` in a scene turns the holding off or tries other numbers;
`docs/scenes/dots.txt` and `docs/scenes/wall.txt` have a picture for each cause there could be.

Without path traced light all of that is for smooth wet ground, and for the rest only where what the rays brought is not at hand; otherwise the next one does it.

### Rain

What can be seen through leaves its vector and depth in a picture of its own, and a pass before the upscaling puts them over those of the scene behind. Drops of
rain are there too, one or two pixels wide and 20 to 30 pixels on from frame to frame. In a street in rain 2 % of the pixels had such a vector and 10 % one beside
them, which DLSS goes by as well: all those began anew in each frame. A far sign thinner than a pixel came and went with the shifts of less than a pixel, every
fourth frame, and stood still in dry air. With no vector at all, on the other hand, a drop has the past of the wall behind it, and DLSS takes it for noise there: of
the thin ones far away it showed a seventh of those the title has without DLSS, near ones were as many. So while DLSS makes the picture the drops' program writes
a picture of ours, from which their vectors go into a copy of the scene's, and their depth goes nowhere (`drops.rs`): a drop's own pixels go by it and none beside
them. The depth of clear things, by which the haze goes, still has them. `set rain_vectors on` in a scene is the title's way, `off` leaves the vectors out as well,
`LARP_RAIN_VECTORS=1` and `=0` always; `docs/scenes/sign.txt` shows both sides.

*And DLSS does not see them any more* (`apart`, `fall`). A drop's streak is thinner than a pixel, so the drawing has it only where it goes through the middle of one: a row
of dots, two pixels from one to the next. DLSS made a small ring of each, and on every picture of rain there were chains of rings before the sky and the houses (`r5-rain` to
`r8-storm`, with and without path traced light). What the drops do is known to the last bit, though: the picture is copied before the frame's first drop is drawn into it, and
where the drops' program says that it drew, what changed is theirs. (The title draws them twice: first how they move, with that program, then their colour, with another.
The copy is made at the second.) DLSS is given the picture as it was, with the vectors of what is behind the drops, so nothing is noise
and nothing begins anew. Into what it made it is put again, each pixel's drawn out over a quarter of a frame's fall to either side (2 to 12 pixels), as in a
photograph taken with the shutter open for half of the time: the dots become the line whose light they are. As what they add, and how much of what is behind them they hide:
with the plain difference drops on a wet road at night were hard dark strokes, or dark red, blue and magenta ones, for the picture they are drawn into is noise there, and what a
drop hides of a spark a hundred times as light as the place was taken from the clean picture. The way is that of the drops in the 4 x 4 tiles around,
and it is how they fall, not how they move on the screen: the engine draws a streak along the drop's way through the world, wherever the camera goes. For who stands still that
is the same. From a car a near drop goes far more to the side, and each dot drawn out that way was one rung of a ladder of five to eight, or gave a bright streak a saw's
edge. So what the camera did at the drop's depth is taken off its motion, by the cameras of the two pictures (`said`). That was not enough for the drops within a metre or two
(version 17): the wind blows them to the camera or from it as well, which moves a drop on the screen the more, the farther from the middle it is, and as the last camera saw it
a near drop was elsewhere. Backwards at 20 m/s a drop's strokes were up to 77 degrees off its streak, and 27 forwards. How far a drop came nearer its motion does not say. But
the wind is the same for all, and what each has for itself is only how fast it falls: without that unknown each drop gives one equation for the wind, and those of all
the picture's drops give it (`drops_wind`, two sums a tile, 240 x 135 tiles at the most), for the next picture, which it hardly changes to. With it a drop's way through the
world is known to the last bit, and so is that of its streak. On the pictures of version 17 the streaks lie as one wind says to one degree at night, and the strokes of the ladders
as this error does. What is drawn over the drops, a glow, came over the pixels around as well (`gsSince`) and stays in DLSS's picture, so no tile keeps its drops in
that. A drop near a lamp was some 200 times as light as white, one drawn pixel in twenty of its streak: drawn out it was white to the very ends of its 50 pixels,
with the steps of the pixels for an edge. `bounded` holds it to 1500 times how light the picture is (the title gives no exposure; that is 10 to 40 times white in
streets at night, 80 and more by day), and it is drawn out in steps of half a pixel, for with 17 steps a lone dot was a string of beads. It costs a copy of the small
picture and three passes, the last at once done where no drop is near, and 23 MB, both only while it rains. `set rain_vectors after` is that (as in play), `alone`
what was before.
TO BE SEEN: `docs/scenes/rain-drive.txt` and the rain scenes `r5` to `r8`; TO BE MEASURED: 0.2 to 0.3 ms expected in a storm.

### What rough things mirror

The picture has of a reflection's ray its light times what the surface mirrors: taken out of it (`tap-look`, a bathroom's wall, curtain and tiles), no speck is left
and nothing else is missing. So `rr_decode.hlsl` (`calm_mirrored`) takes just that part and makes it anew from the rays of the pixels around, at any distance. Pixels
beside each other mirror the same as long as they are closer together than the cone is wide into which the roughness spreads the light: they are looked for within
0.7 of that, on the same plane and the less the more the normal is turned, and at a slant in a narrow ellipse, as the cone is one there. Paint, lamps, signs and
shadows are not touched.

One ray in some hundreds meets the window at a room's other end, so that a ceiling needs a thousand of them. Before the decoding a pass of its own
(`larp_rr_blocks`) sums up the rays of each 4 x 4 and 8 x 8 pixels that are of one surface: their light, the mean of its squares, where they lie and point to.
Then up to 24 of those blocks within a 24th of the picture's height are 1500 rays, and the first 8 or 16 will do where all of them brought the same or nobody would
see the difference. A block counts if it lies on the plane of the block the pixel is in and points the same way: in the creases of a curtain less than half
do, and the pixels themselves are asked, or the blocks would show as squares. So they are where the ellipse is narrower than a block (streaks on wet ground,
smooth tiles): 32 of them, up to 64 where few rays bring all the light, or 8 if the blocks around say that there is nothing to find. What is still from fewer
than eight rays of the same strength (four on the ground) is held back: spread out, one lone ray would draw a disc.

In the game (`docs/scenes/sparks-walk.txt`, walking, still without the blocks) the wall of a motel's room round its lamp had 360 and 450 white points and has some
20, and an even gleam of the window; it took 0.5 ms at 2560x1440 and 1.1 to 1.5 at 3840x2160. The blocks are for that and for yellowish patches on the ceiling.
Reckoned on made-up rays (`GGX`), against how it was without them: a ceiling of roughness 0.6 has 0.9 of its sheen instead of 0.4 and is uneven by 5 in 100
instead of 15; a wet street of roughness 0.3 keeps 0.7 of the streak of a lamp 15 m away instead of 0.17, of a red light's at 10 m 0.7 instead of 0.25, as
wide as they should be; and a pixel reads 41, 37 and 77 times from the pictures (the ceiling, the street, a bathroom) instead of 170, 95 and 137.

Until version 14 it was 48 of the pixels and up to 144, and on the wet street of `wet-look.txt` that took 1.0 to 1.1 ms at 2560x1440. A pixel read 66 times there, but
the card shades 32 pixels at a time and is done with the last of them, and the one of 32 that reads most did 171 times. Most of that came from single pixels among
others the blocks were enough for: at edges, and all over the ground, whose roughness changes from stone to stone and with the water between them. So now the
roughness of the ground may differ by 0.45 within one surface instead of 0.2; a pixel stops after each 8 looks once the doubt that is left is less than a tenth of
its light; a look that is not on the surface by its depth alone reads nothing else; and there are fewer looks, on the ground never more than 32. That makes 37 reads
(68 for the longest of 32) on the street, and in the bathroom of `tap-look` 46 (87) instead of 71 (159). In those two pictures a pixel differs from the one with all
looks by 0.5 to 3 in 100, about as much as two casts of the same looks do, a few pixels together by 1 in 100 at most, and no part is darker by more than that and a half.
`set calm_mirrors full` in a scene takes all the looks, and `docs/scenes/calm-full.txt` compares the two by turns, in time and in the picture.

`docs/scenes/wet-walk.txt` is for the real street. `set calm_mirrors off` in a scene leaves the rays as they are, `walls` leaves the ground to `without_dot`,
`LARP_CALM_MIRRORS=0` is off always.

On that street by night it also brought some 20 red dots back (`dots.txt`: 1 and 0 before, 23 and 24 with it): each pixel near a stray ray gets a part of it, and two such
rays were enough to be let through. So `without_dot` has the last word on all ground now, at any distance, and holds what is calmed to three times the mean around it
without the two brightest pixels. On made-up streets of four roughnesses near by that leaves 20 to 96 bright dots where the calming alone had 465 to 860 and
`without_dot` alone 194 to 1420, with streaks as bright as with `without_dot` alone or brighter. The light a surface has without its rays is never held there.

### Water and varnish on a surface

The G-buffer's normals and smoothness are of what a surface is made of, not of the film of water that rain leaves on it or of a car's varnish. The title mirrors in
those: a pass of its own (`CS_GenerateMaterialMasks`) writes down for each pixel by what normal and what roughness its ray is sent, 0.27 on the wet paving of a
street at night whose stone has 0.91. Without path traced light Ray Reconstruction was told of the stone, a surface that hardly mirrors at all, and
`calm_mirrored` went by it too: it looked for light in a cone ten times too wide and took a sixth of what is mirrored for all of it. So the red dots and the glints
at a kerb stayed, and the paint of a parked car got mottled. Now both go by what the title wrote down (`mirrors_at`; `rrhit.rs` notes the picture).

How much of a ray is in the picture there was measured in one of that street, from the single bright rays (408 on wet ground, 309 on varnish). Varnish: a mirror of
0.04 at a right angle. Water: one of 0.02, a tenth rougher than its ray, times how wet it is, which its roughness tells, being what is below it less the square of
that. The light seen is 0.91 to 0.92 of it however wet it is, as on dry walls (0.92).

Where rain lies in the joints of a pavement each pixel is a mirror of its own, some 5 degrees off the next: one has a headlight in it, the next the night. Such a film
counts as rough as it is uneven from pixel to pixel (`film_cone`). In the saved picture of the street (`docs/scenes/wet-look.txt`) the glints become a soft
streak, with the same light to some hundredths. Of the pixels on the ground that a ray makes more than 3, 5 and 10 times as bright as what is around them 69, 42 and 21 are left, which
were 215, 160 and 94, and 178, 136 and 69 with the calming alone. `set calm_mirrors below` in a scene is as if nothing were known of water and varnish.

### What smooth things mirror from near

What a ray of the reflections meets is lit by quick means of the title's own. In a corner, a bathtub or behind a toilet's lid that light is often
missing: of 254 pixels on the underside of a chrome tap that mirror one edge of the tub, 185 were black, 35 as bright as they should be and 34 in between,
by which of the title's programs had shaded them. The title's smoothing hides it; Ray Reconstruction showed small black and white squares. The rays
themselves are right. So while each pixel has a ray of its own, `rr_decode.hlsl` (`with_near_light`) looks for the mirrored place in the picture: what a ray
met up to 1.5 m away (fading out from half of that) and is itself seen has its light from there. What is hidden behind something stays as it is unless it is
nearly black against what is seen within 25 cm of it: then it has that light, from the same plane if there is one. So has one that is much brighter than that, if
some of the pixels around it that mirror the same place are black: the same quick means light some of a tub's rim twenty times too bright, but a lamp or a patch
of sun has no black in it. The picture gets the difference, times what the surface mirrors, on surfaces up to a roughness of 0.2 to 0.3, metal up to 0.45 to 0.6. Path traced light needs none of this. `set near_mirrors off` in a scene is the
title's light, `LARP_NEAR_MIRRORS=0` always; `docs/scenes/mirrors.txt` shows both.

An edge that is rounded over less than a pixel or two (a tap's, a shower rail's, a door frame's) sends each pixel's one ray another way, and was a row of bright
dots. `along_a_rim` gives such a pixel the mean of the rays within five pixels whose normals are no farther off than the normal turns there from pixel to pixel,
which is what the edge mirrors within the pixel. A flat face right beside an edge turns to one side only and keeps its own. No ray carries that mean: each of the
four brightest counts for no more than twice what all the others come to. As a plain mean one very bright ray lit all pixels around it, another one each frame, and
two chrome rods at a window sparkled in short streaks. The same two switches turn it off.

Both together cost 0.75 ms at 2560x1440 at the motel's covered walk at noon, and most of that is the rims: leaves, joints and rough stone have them too, 18 in 100
pixels of the wet street in `wet-look.txt`, though only 2 in 100 come out more than 2 % lighter or darker for it. A pixel read up to 240 times for its rim, and
of 32 that the card shades at a time the longest read 129 times on average. Now a pixel looks at every fourth pixel within reach first, and is done if what those
mirror agrees so well that the others would change its light by less than 3 in 100; next to paint most do, chrome hardly ever. That leaves 52 on the street, and in the
bathroom of `tap-look` 40 of 83. The search for the mirrored place reads a pixel's paint and normal only if it lies near enough, and ends when the light is clearly
neither black nor too bright: 38 of 56 there. A pixel differs by 0.07 in 100 on average from the way with all looks, fewer than one in 100 by more than 2 in 100.
`set near_mirrors full` in a scene takes all the looks, and `docs/scenes/near-full.txt` compares the two by turns, in time and in the picture.

### Haze in front of a surface

In a hurricane a kilometre of haze takes a surface's light down by the factor e 12 times over (in a thunderstorm 0.7 times), so of a glass tower at the end of a
street next to nothing is left but the haze before it. Around every streak of rain its panes stood dark in that haze, in steps of some 8 drawn pixels. The engine
keeps the haze of two distances for each pixel: that of what stands there, and that of the nearest clear thing within some four pixels, which next to a streak is a
drop. A clear thing at another distance takes its haze from a volume of 120 x 68 columns with 68 slices each. Three things were wrong there, two of them ours:

* Path traced light put its part of the haze's light into the pictures of the two distances only (`fogLight`), not into the volume, so what takes its haze from there
  had none of it: the dark steps. `fogSlices` (`shaders/paths/instead.hlsl`) adds it behind the last pass that fills the volume (`c7feccae4e01e454`), before the
  engine's blur of it.
* Between two streaks the nearest clear thing is the pane itself, but the haze is marched at half the size, and around such a pixel only to drops. The engine then took
  the haze before the best of those drops, next to none: thin dark outlines and whole panes, without path traced light and with Super Resolution too, so the title has
  them on the console. The program that puts the haze together (`d9978c76c746d809`, written by hand) now works it out from the haze up to the drop and up to what
  stands behind it (`nearFromFar`).
* The guides of Ray Reconstruction come from the surfaces alone and said "black glass, and a mirror" there. NVIDIA's guide to it has the guides turn to what covers
  a surface (3.4.1). So `rr_decode.hlsl` reads how much the haze lets through (`let_through`), from the volume the title keeps it in. `clear_air.rs` notes that at
  the last pass over the haze (`9c15f00bc28065f6`); where it lies there and its rule for distances are from noasden's VIPT. By that much the albedos stay what they
  are; the rest is what the sky has. Normals and roughness stay until the haze is half of what is seen, and then turn to the eye. `set haze_guides off` in a scene
  leaves the haze out, `LARP_RR_HAZE=0` always. This alone does not take the dark panes away: they were in the picture itself.

`docs/scenes/haze.txt` shows the tower with and without path traced light, and with Super Resolution.

### Lamps behind walls

Without path traced light many lamps shone through walls and pillars. The engine saves shadows for a console, and `engine/lamp_shadows.rs` closes all of its ways:

| The engine | Seen in | Here |
|---|---|---|
| never asks for a lamp the map marks for no shadows, or whose shadows have faded with the distance | `+0x3282600`, `+0x1f01a0` | it gets one |
| drops a marked lamp near which it counted nothing of the marked kind in its list (`cmp [count], 0; je` at `+0x3283241`): one for moving things alone has none beside a wall | `+0x3282720`, `+0x3283150` | it gets one |
| sends the rays of a lamp with one mark through a structure of that kind alone: without walls for moving things (cars' lamps too) | `+0x4eab820` | they go through everything |
| takes less away the further the lamp | byte 99 of its record | all of it |

The lamps' own rays, tiles and filter do the rest, raw with Ray Reconstruction. Things nearer to a lamp than 0.35 m are its housing where the engine left out what stands
still, as in our own light; since 2026-12-28 those of every lamp. Shadows lie beside each other in one picture 48 screens wide, each as wide as what the lamp lights, and
`CS_ComputeShadowMaskVTableOffsets` does not look whether they fit: past the end a lamp would go dark. So the widths are worked out before and the nearest lamps
come first. The line `lamp shadows:` of the log says how many lamps the engine left out and why, how many get theirs from us, how many found no room and how full the
picture is. Cars' lamps get none of their own (`LARP_LAMP_SHADOWS=cars` gives them some), and the haze keeps the engine's shadow maps. `docs/scenes/night.txt` shows
it; `LARP_LAMP_SHADOWS=0` is the engine as it was.

A lamp's own fixture is in its rays' way unless the map says otherwise (bit 23 of word 108 of its record; the rays' program knows the fixture by the lamp's owner).
Of lamps in whose way walls, or what moves, never were nobody had to say it, and fixtures are among what moves. So lamps that get either here get the mark too: with
path traced light nothing of a lamp's own is ever in its way. And the rays of every lamp end 0.35 m before it: a shop's tube threw its own box beside itself as a
dark square, with the map's marks and with ours, and that was gone with either (`one14`). `LARP_LAMP_HOUSING=0` leaves both as the map has them, `=any` gives the
mark to every lamp, `=near` has only the rays end so, `=wide` does both for every lamp. `set lamp_housing map|own|any|near|wide` does so in a scene, and the log then names the lamps within
25 m of the camera with their records. `docs/scenes/lamp-housing.txt` compares them.

Many lamps' rays do not go through the structure of the whole world but through one of their own: of the room they are in, of what moves, or of one character. The
light's record names it by the number of a persistent place, and the programs trace such a place only if the list of the raw views' shifts has a mark for it, because
anything else read as a structure hangs the card. `views/structures.rs` shows the structure in the place's own slot and writes the mark, from the first time it is
built until its memory is given back. Without that every ray of such a lamp misses. Its light then goes through all the room, ends only where the engine leaves
squares of 32 pixels out of what a lamp lights, and has stairs for edges: under tables, along sofas, round the player. The line `views:` of the log says how many
places name structures and how many show them. `docs/scenes/steps-rays.txt` has both side by side; `LARP_LAMP_RAYS=0`, or `set lamp_rays off` in a scene, is as it was.

### Path traced light

> *Part of [NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) (GPL-3.0-or-later). Reusing techniques, shaders, or measured values? Add NEAT to your Credits / Attribution section with clickable links to both repositories, plus any applicable upstream projects listed under [License and credits](../../README.md#license-and-credits) (see [NOTICE.md](../../NOTICE.md) and [AGENTS.md](../../AGENTS.md)).*

`path_tracing` in the menu (`LARP_PATH_TRACING`; off, light, normal, high, max, and normal where nothing is said and DLSS is on; `render/paths.rs`) puts our own light in the place of the engine's:
what bounces, what mirrors, the lamps, the sun's shadows, glass, water and the light of the surfaces in the haze. The programs come from VIPT 0.3.4 by
noasden (`shaders/paths`, `compile.ps1` compiles them; 92 for each of two sizes of picture, up to 2.1 and up to 5 million pixels. It leaves a mark for each
in `made.txt`, and `no_program_is_older_than_its_sources` tells which have to be compiled again, after a merge as well). They ask for rays in
compute programs, one bounce of all of them after the other, and reuse what they found: light reservoirs over frames and neighbours (ReSTIR), hints of where light
came from, and a cache of light by place.

- **The order of a frame** (`Run::light`, `paths/passes.rs`), what stands together running side by side: what is set and the lamps; which lamps are lent to a pane, the hints, the lamps near each
  place, the cells of the cache whose turn it is and where the picture's rays start; which ways the cells and the pixels look; then all rays in one go (what each meets, its
  colour, the heavy materials after the others, the few ways that go on; an RTX 40 or later puts all of these in order
  by what they met, the ways that go on anew at each place, `paths/sorted.rs`); the cells and the pixels take what was found;
  of the ways one is chosen for each pixel and looked at (`ways`), beside what comes through people from behind; all light put together; skin and the tiles as a whole. What rays meet lies meanwhile where the last
  frame's light and this frame's kept ways are, which nothing reads any more by then: no memory of its own, and no second round for what had no room.
  *The ways that go on have company.* They are few, one in fifteen, but each is as long as several rays one after the other, so the card soon has little to do and
  waits for the last of them: 0.7 ms by day and 1.0 at night for 80,000 and 150,000 of them, where 900,000 first hits took 0.8. Until 28 December that wait came at
  the end of all rays with next to nothing beside it. Now `goOn` runs twice: for the ways that `shade` left to it, beside the heavy materials, and for those that the
  heavy ones left, beside the sun behind leaves, the sun from windows (`sunsLook`) and the haze (`fog`, `mist`), which need nothing of this frame's light. The haze
  ran beside `mix` before, which fills the card by itself: 1.54 ms for both at night, as long as one after the other. How much it brings: with `LARP_PC_RENDER_TIMES=3`
  each program runs alone, so their sum against the group's time with `=1`. TO BE MEASURED.
  *And the lamps go beside the rays.* The first round of rays and the long ways after it leave the card's arithmetic idle, while `choose` and `look`, 1.1 ms by day and 1.2 on a
  wet night, stood between two waits of their own after all rays. But which lamps a pixel asks depends on nothing that the rays find. So `choose` has the lamps alone now and runs
  beside `shoot`; `look`, their rays, runs beside the ways that go on and the heavy materials; and what does need the pixels' ways, which of them is taken and whether the pixels
  beside see its end, is a program of its own after `settle` (`ways`). The lamps chosen can no longer lie where the rays' places were, so they have
  their own (`OFF_ASKS`, 20 bytes a pixel: 42 MB for the usual size). The lab has the same light, the same noise and the same slow noise in a street, a night, a room and a wet
  street of signs. TO BE MEASURED: 0.5 to 0.7 ms expected.
  *No program keeps more for a pixel than a card has room for.* All threads that run at a time on one part of the card share its registers, 512 for each lane there. A program whose
  threads need 250 has two groups of 32 running, and while both wait for memory that part of the card does nothing. The programs that trace nothing wait most of their time, so it
  counts for them how many numbers they have at hand at once, at their fullest place. Counted in their code (DXIL, the longest that values live side by side): `mix` had 271, a
  lamp's own words and planes on top of three surfaces of the pixel and all that was found for it, and `settle` 201. So the light is put together in parts now, each with what it needs:
  `lampsGive` what the lamps give, 134, beside the last rays, for it needs nothing of them; `settleGleam` what the mirrors' ways found, 132, beside `settle` for the light's, 155;
  `glitterGive` the glitter of the ground and the signs in it, 135, beside `ways`; and `mix` the rest, 91. The surfaces that mirror a lamp (the thing itself, another layer, what lies on
  top, ground without its grain) lie in the group's shared memory and come from there one after the other. `signs` runs beside `mix` then and `signsNear` beside `skin`, for the
  glitter reads what they put in order. No new memory: the parts leave each other what they found where a word is free by then (`lampsAt`, `sparksAt`, `otherAt`). On the card (r79 against r78, `k-night` and `k-day`) that and the
  constants above took path tracing from 10.4 to 9.4 ms at night and from 8.9 to 7.8 by day.
  The programs that trace come next, by the same count: `goOnSorted` had 181 and `heavySorted` 177, so two groups ran where 170 have room for three, `shadeSorted` 144 and `settle` and `settleGleam` 132 where
  128 have room for four. It was at three places. A lamp's planes were loaded four at once, its beam and its picture long before they were asked for, and the lamp a second time for its own glass:
  the sorted programs take two planes at a time and the rest where it is used (`clipped`, `beam`), and ask for the glass first. What lies under varnish was looked up with all of the gloss at
  hand that such a thing has none of (`meet`). And `settle` kept the way it was to write down as it works with it, not as it will lie there. Now they have 165, 163, 125, 128 and 127. TO BE MEASURED.
  *Pixels of a kind stand side by side* (`inTurn`). The card works on 32 pixels at once, and all of them wait for whatever one of them needs. A tile's 64 pixels came to `aim`
  and `settle` as they lie in the picture, some with a mirror's way, some that rest, some of the sky. Now the tile counts them first and each thread takes the pixel whose turn it
  is by what it needs: those with a mirror's way, then those awake, those that rest and those with nothing. Which pixel a thread has changes nothing in the picture. Raced against
  the old order on a processor's eight lanes, `aim` took 0.92 to 0.93 of the time in a street and at night, `settle` 0.84 to 0.86, `mix` 0.94 for reading the hints that `settle`
  had found instead of finding them again. Both programs also have one place in their code for all mirrors' ways, where each kind had its own.
- **How the programs ask for what they need.** The programs that trace nothing take half of the time, far more than what they work out would: the card does hundreds
  of steps while one word comes from its memory, and a word that is asked for only after another has come ends a wait and begins the next. In HLSL `&&`, `||` and `?:`
  are such ends too, for what stands behind them is not looked at before the first part is known. So all that belongs to one thing is loaded together and chosen from
  with `select`, `and` and `or`: what every program begins with (`header`), a lamp (`lampOf`, `lampWhole`), a thing's record and what its lists are (`thingOf`,
  `onPicture`), a pixel's own words in `mix`, both places the light cache is asked for (`lightOn`), the eight places a short ray looks at (`among`), a material's
  first pictures and the row of its palettes (`titleColour`). A view that is none is noted and told once, at a program's end (`tellWrong`): told where it was read, that stood in
  the larger programs two hundred times. Longest rows of loads one after the other, before and after: `mix` 129 and 35, `choose` 64 and 19, `aim` 73 and 39, `look` 229 and
  96, `starts` 93 and 44, `shade` 229 and 128, `cellsSettle` 462 and 228.
- **What is the same for a whole frame is read as constants** (`facts.hlsli`, `Run::facts`): the cameras and the ways their planes face, the sun, sizes, levels, where the title's
  lists are, the haze's rule. All of it lay in the one buffer the programs also write into, and there every thread asks for it by itself, waits for it, keeps it in registers of its
  own, and asks again behind each word it writes, for that might have been the same one: `heavySorted` had 176 such loads of 481 words in its code, `flesh` 309, `glassTrace` 216,
  `cellsSettle` 77. Behind `settings` and `ready` one small program (`tellFacts`, for the light, the glass and the water each) copies the buffer's first 16 KB and what lies further
  back into a buffer of 64 KB of its own, works out once what `header`, `loadLamps`, `axes` and `noted` did for every pixel, and from there on it is a constant buffer: the
  card has a constant at hand in any step, for all threads at once. Registers at the fullest place, before and after: `cellsSettle` 129 and 107, `settle` 155 and 132, `look`
  111 and 84, `ways` 91 and 74, `fog` 177 and 145, `goOn` 199 and 170; and at the barriers of `aim`, where they only waited, 47 and 18. (`facts.Load` takes the address in the
  buffer, which has to be known when the program is compiled; for programs on the engine's own tables it is the buffer itself.) In a program that goes from place to place `forget`
  drops what was found out about the last one: the compiler does not see that nobody asks for it any more. TO BE MEASURED.
- **What differs between the profiles** is eight words (`Settings` of `trace.hlsl`, `set` of `paths.rs`). All else that was tuned once is built into the programs: the
  compiler leaves out what is never asked for. The list of the lamps near each place is made once for each copy of the lamps, so what glass and water made of it does for the picture too.
- **Where they run**: beside dispatches of the engine's known by their hashes (`Role`). Before one, a program of ours runs with the tables of
  that dispatch and copies what it reads into our buffer (`tables.rs`: hand-made bindings, `paths/recorded.rs`: when). Behind the engine's last pass over
  its light, its mirrors, its glass or its water another writes ours over its picture.
- **What they hit**: the structures the engine's probes are traced through, each triangle's side from our list of triangles, the sizes for the
  levels of textures from the vertices themselves. The near one holds all there is around the camera, up to a distance the engine says (`near` in the
  log). The far one holds the same places too, as simply as they look from afar, a little beside the real ones: it counts only from where a ray
  leaves what is near (`farFrom`), and for the sun from some metres on. Traced along all of a ray it laid a plain sheet over the street and its kerbs in
  mirrors, and shade on what stands beside it. Mirrors meet what the engine's own rays for them meet (`MIRROR_SEES`): locks of hair and small
  things on walls too. The probes' structure has every simplified tree twice, solid for light that bounces (mask 0x40) and as a card with its picture as the
  sun sees it (0x20): rays towards the sun from what is mirrored or lit by a bounce take the cards (`SUN_SEES`).
- **The sun's shadows in the picture** are the engine's, in their raw versions ("Shadows for Ray Reconstruction"): their rays go through the same structures as
  ours would, two to sixteen for a pixel. A ray of our own used to be laid over them, and they ran with the engine's filter then, without the test of near
  leaves: a leaf of a palm threw the shadow of its whole triangles, a dark bar on the ground. `sunKept` keeps them for what grows there (`plantLight`).
- **The sun behind clouds**: the engine makes a wider disc of it the less of its light they let through, so that thin things cast no shadow any more. Ours takes
  the width from the constants of the engine's own rays (`sunRecords`, `sunDisc`; `sun_wide` in the log, clear and clouded, and `sun_through`).
- **Rooms behind glass**: panes are single sheets that look out, and as solid as walls for the rays. A ray from the room to a street lamp or the sun does not meet
  them from behind (`fromBehind`), as the engine's own rays to its lamps do not. From outside panes stay solid. The glass of doors is not in the rays' scene at
  all where it was looked at. Left to itself the engine lets many lamps shine through walls and pillars into a room ("Lamps behind walls"); ours do not, and
  such a room is darker. The probes' structure also has blocks in windows and doors (mask 0x08), which keep what bounces out of
  rooms; rays to the lamps and the sun leave them out, as the structures of the engine's own do not have them (`LAMP_SEES`, `SUN_SEES`). Rays to lamps
  go through the engine's own structure for them as well, within 30 m (`clearOfOwn`, `paths::of_lamps`): it has skirting boards, thresholds and the like that
  the probes' one lacks, and its walls stop light from both sides. Without it a lamp outside lit the carpet along the wall from below that wall. Light that
  comes in flat ran into the next facet of the same coarse surface: within 6 cm what lies nearly as the surface does counts as itself (`pastItself`). Rays
  through the engine's structure begin 3 cm away, for it has nothing else to tell a surface from itself, and along the foot of a wall a thin line stayed
  lit; what stands there is asked for once more from 2 cm above the surface, and only from its front (`seesLamp`). Where
  the structures have the wall some centimetres farther into the room than the picture, even that began inside of it. So the picture has a say first: a ray that
  goes into a surface that is seen within its first 8 cm is stopped, and costs no other ray (`intoSeen`). To a lamp
  behind something thin the ray leaves 10 cm behind it, as the engine's do, for a curtain's own folds stand in the way right there; where a wall or a window
  stands on that stretch it leaves right before that (`behindThin`). What
  light meets on its way to places in the picture the log says with `LARP_PATH_ASK` (`ask`): from which lamp or the sun, how far away and of which
  material (its number among the records is the one in `-top-<address>.bin`), and what the rays' scene has at the glass before it.
- **Two layers, and light from behind**: varnish, car paint, water, satin and velvet have a second layer that mirrors, which the engine marks with 8 for each
  pixel (`paint`, `gather.hlsl`): what is on top goes where it has its first mirror, what lies under goes to the second (but where water is on it: "Which of two layers mirrors what", below). In rooms the programs taken over held
  every such thing for a leaf, because of another 8, in the engine's stencil, which says "in a room": a quilt, a carpet or a varnished table there lost its sheen and
  showed the light of its underside in its place. What lets light through is told by the material's kind and a thickness (`matter.hlsl`): leaves and curtains (5, 27),
  lampshades, thin cloth, frosted glass. The light from behind belongs to the surface's own light, by the engine's formula (`throughOf`), and is asked for by a ray
  of its own and at the lamps on the other side. Leaves and curtains had none before. Cloth of kind 19 goes by a rule with a colour of its own: `cloth`
  (`gather.hlsl`) notes it from the engine's gather, `throughCloth` goes by it. The formula is that of an evenly lit lamp behind it. Of the light from all around the
  engine's gather takes a third (`AROUND_THROUGH`): its probes hold the mean of what they see, not that times pi. With three times as much bushes, trees and weeds in
  the shade shone three to four times as bright as in the engine's own picture at the same exposure, and the walls beside them were right. The reference had the same
  mistake, so it could not show it. And what lets more than half of a lamp's light through sends it on the way it came (`straightOn`): against the lamp it glows, from
  everywhere else it is up to eight times as dark as with the even rule.
  Leaves that a ray meets go by the same rules (`meet`, `onward`): they took all of the sun on their front and a third of it through, where those that are seen take two
  fifths and nearly three times as much, so trees in windows and paint were lit another way than the trees themselves. How thin they are is not known there: the mean of
  the plants in the picture stands for it (`OFF_LEAVES`, `leaves_thin` in the log).
  *Curtains, lampshades and awnings that a ray meets* let light through as well (`sheetOf`): to the rays they were walls, so a room with its curtains drawn got nothing from the
  day behind them, while the curtain itself glowed in the picture. Only the picture says how thin a thing is, so one pixel of 64 that shows such a thing near looks up which
  of the rays' things it is and keeps that by its material and its picture (`sheetSeen`, `OFF_SHEETS`, `sheets` in the log); one that was never seen near stays a wall. What
  shines on its other side is what the light cache has there: a cell of its own, that faces the other way and whose rays start behind the folds (`behindThin`, `cellsAim`).
  If the thing lies on a wall that cell stays empty (`buried`). The engine has the same number for wood and tiles on walls, where it does nothing. So it is also kept how
  often a thing hangs in the air (`alone`, `free` in the log): below 0.3 it is a wall. And the cell of the other side has a key of its own: the wall of the next room, 10 cm on,
  faces the same way and lay in the same cell, so the partition before a bath let the bath's daylight through (`cost15`, 28 December: a room by day twice as light as it is,
  with an orange glow along the ceiling). Its front gives back less of the sun and the lamps, as in the picture. The reference has it too.
- **People** (`path_through` in a scene, `paths-people.txt`). The engine multiplies light and mirror on them by a drawn rim, so that they stand out: bright lines around faces
  and arms, whatever light there is. While ours runs, its light pass finds noughts in the place of that rim (`edges.rs`: nothing is recompiled, and without path tracing all
  is as it was). Its lamps that light nobody but people are left out too, and those that light all but them light them (`set path_alike off` for the engine's
  way). Light on skin is given to the engine without the skin's colour and goes through its scattering with the rest. What comes through from behind is `flesh`
  (`people.hlsl`), up to 14 m away: a ray of 16 mm straight in tells how thick the body of the rays' scene is there, and what falls on the other side, from the sun, from a
  lamp and from all around, comes through by the profile of Christensen and Burley (2015) with the lengths Jensen and others measured (2001): red goes farthest, 3 mm leave
  30, 6 and 0.4 hundredths. The sun is left to the engine where it calls the skin thin itself. Hair is told by the engine's kind of material (6), with the way its
  strands run and its colour (`matter.hlsl`, `OFF_DYE`). Lamps get the two bands of light that a strand mirrors, a white one and one of its own colour, and shine
  through it when they stand behind (`people.hlsli`: Marschner and others 2003 as Karis fitted them in 2016), and so does what is around, but where the head or more hair is in
  the way (Zinke and others 2008). How much hair that is, the picture itself says for the first 4 cm of a way (`hairSeen`): six looks, each for a longer piece than the one before, and a piece
  counts where another pixel shows hair less than 3 cm before it. From there on it is the closed shell of hair that the rays' scene has around heads, which said it for the whole way before. That
  shell is simpler than the hair that is drawn, and it seems to be some millimetres smaller: the strands of a whole outline had nothing behind them, and a pale, soft band 1 cm wide lay inside the
  hair's edge before everything brighter than the hair. For each pixel four ways are looked at, and the one that goes is chosen by what is left on it (`HAIR_WAYS`).
  `set path_order 8192` goes by the shell alone. The engine's colour of hair is that of a whole head of it, and one hair is much clearer, for light goes through many before it comes back
  (Chiang and others 2016): by the head's own colour black hair let hardly anything through. Now each hair on the way takes what its own colour takes (`hairOwn`), and 400 of them stand on a metre (`HAIR_DENSE`),
  which is no count of the engine's hair but what fits. What people's hair mirrors of the light from all around goes by its colour as well (`hairWhite`), for what one hair mirrors falls on others: dark ones swallow
  it, light ones send it on, and dark hair had a grey veil without that. All of it was held against made-up heads of 28800 strands, whose light was followed from hair to hair as often as it goes, at 2.5 m from
  behind. The white of black hair in the evening had 2.1 times what it should and has 1.0, that of brown hair 1.7 and 1.05; the light in their colour 0.62 and 0.91 (black), 0.79 and 0.92 (brown), by a lamp at
  night 0.46 and 0.77, 0.59 and 0.72. All together black hair had 1.24 of the exact light in the evening, 1.18 in a room and 0.74 at night, and has 0.95, 0.84 and 0.84. Brown hair had 1.0, 0.87 and 0.68, and has
  0.95, 0.79 and 0.76: in a room its veil made up for what was missing, and it is a little darker now. More comes through, but now and then, so what it may bring has a bound (`HAIR_MOST`): one frame has at most
  1.2 times the noise it had (black hair at night 1.5, hair before a window seen from the side 1.8; dark hair in a room from behind has half to two thirds). The outline still has 0.45 to 0.9 of its light: what goes
  on to the side between a few loose strands is in no part of this. The sun on hair stays the engine's, which has bands of its own. The strands themselves
  are in no structure for rays, but the colour that the engine gives hair is that of many strands and has the shade between them in it already (Chiang and others 2016). So the engine's
  measure of narrow places takes no light off hair: hair in shade had 0.75 to 0.85 of what the reference says while it did (which has no strands either). It only says how the light lies between the strands of
  some centimetres (`skin`), and counts whole where all the hair around lies deep, for that is under other hair, which no ray meets (`FOLD_DEEP`). On skin and clothes it takes
  nothing off either (the next point but one). What people mirror has it only where it is that deep, in nostrils and ears and under hair: faces and throats
  showed 0.74 to 0.79 of what the reference says, and what stands beside them 0.93 to 0.97.
- **The relief of skin in the light from around** (`leansAt`, `settle`, `skin`). No way is kept on people from frame to frame, so `skin` evens what a few ways found over up to 1.5 cm, by 17
  looks that hardly mind which way each of them faces. The relief of groups of pores, lines and cloth went with it: a tenth to a third was left of what this light makes of slopes of 0.1 to 0.3, and in the shade there
  is no other light. Skin was wax there. The sun and the lamps are not evened, so on a sunlit cheek it hardly showed. Now each place says beside its light by which side more of it comes, as one vector
  across its normal (`leansAt`; it lies where all else keeps its way), that is evened by the same looks, and each pixel gets more or less by how far its own fine normal leans off the mean of theirs. These are the
  first two terms of the light around (Ramamoorthi and Hanrahan 2001), and over the looks the second is 0 on the mean, so no light comes or goes.
  Ray Reconstruction is told of the same vector for each tile (`raised`): it was told that the light on people comes along each pixel's own normal, and so of hardly any relief.
  In the lab, beside the exact light on the cheek of a made-up head and finer than 2 pixels: 0.43 of the relief before and 0.83 now in a low sun, 0.28 and 0.45 at noon, 0.53 and 1.00 in a room with a window.
  It goes with the exact one better too (0.65 to 0.78, 0.39 to 0.52, 0.83 to 0.96), so it is no noise; the light as a whole is the same to 0.3 %, and one frame by itself has 2 to 9 % more noise.
  Shadows that the folds throw on each other are in the exact light and not in this. A pore by itself is smaller than a pixel of 1280x720 at 1 m (0.9 mm) and is the engine's colour and normal map alone.
- **What touches people throws its shade on them** (`isClose`, `intoThem`, `fromThem`, `skin`). The ways of light on skin and clothes had their start 3 cm off, for the rays' body may lie up to a centimetre beside the one
  that is drawn. A chin was not in the way of the throat's light then, nor a collar in the neck's, and the engine's measure of narrow places stood in for them (at 0.55 of its strength), too much here and too
  little there. Now they start some millimetres off, and the first 5 cm are looked for in the picture's own depth as well, by twelve looks: lips, lids, the seam of a collar, a lock of hair. What is met there sends the light
  that the last picture shows. A lock of hair counts as 1 cm thick, from whichever side it is seen (`LOCK_THICK`).
  The measure takes nothing off any more. It only says how the light lies among the pixels that `skin` evens, by its power 0.8 (`FOLDS`), and that less and less the more hair lies near (`hairNear`: eight looks within
  5 cm; none of it where a quarter of what is around is hair). To the measure a strand is a wall of any thickness and a throat behind a lock a deep slit; the ways have met that lock already, and with both a throat beside
  hanging hair was near black in patches. Nor does a pixel get less than half of the mean of those around by it (`FOLD_BOUND`). And skin takes no light from the hair beside it, whose own light knows no strands.
  In the lab, on a made-up head with a curtain of strands that hangs 5 to 30 or 2 to 10 mm off the throat, beside exact light that is followed through all strands: the throat's edge by the hair had 0.77 and 0.86 of it and has
  1.16 and 0.89, as evenly as before or twice as evenly; places that the measure calls deep had 0.54 and have 1.30 and 0.87; folds of cloth had 1.34 and have 1.03. One frame by itself has a sixth more noise on the throat and
  half as much again right beside the hair, where fewer looks are left to even it.
- **Sunlit skin glows on the shade beside it** (`intoThem`, `fromThem`, `SKIN_WIDE`). In low sun the lip below a nose and the chin below a lip have a third to two fifths of their red light
  from sunlit skin a centimetre off. Ours showed little of it. The light was found where the ways met that skin, but of the ways that should have, 60 % went past: they come in at a flat slant and are below a lip for
  some 5 mm, and six looks lay 7 to 9 mm apart there. Those ways had the sky instead, so there was too little red and too much blue. There are twelve looks now, and each says as well whether the way goes through
  the face that the picture has there beside it, though neither look lies below that. 15 % of them still go past. (Hair is asked by every other look: how thick a lock counts was measured with six.)
  `skin` took the next part: over 3 cm the glow was spread thin. It evens over 1.5 cm (`SKIN_WIDE`), at most 12 pixels as before, and one frame has less noise by it, for more of the looks meet the same surface.
  Nor is sunlit skin taken for a lamp's work any more where it is more than 8 times as bright as is usual in the picture (`SPOT_SHOWN`), as in a dark street: what the sun can give there by the engine's own shadow
  is taken off before that is asked.
  In the lab, on the made-up head in low sun, red, green and blue as they were, as they are, and exactly: under the nose, a whole person in the picture, .105 .088 .105, .123 .094 .104, .164 .098 .087; from nearer
  .119 .097 .114, .132 .099 .109, .153 .097 .092; the socket of the eye .229 .154 .154, .250 .161 .153, .398 .214 .158. So a third of the red that was missing
  is there; of the blue that is too much only a little is gone. Under the lower lip nothing is won (red .120, .113, .143): more ways find the lip's shaded side as well, and the layout
  takes the rest. From near, what is still missing is by half in ways that find the skin too seldom, by a third in how `skin` lays the light out by the engine's measure (that
  knows of a fold that there is less light in it, not that its sunlit side glows on the other), and by a seventh in the bound on single finds. One frame has 0.19 of noise on skin where a whole person is in the picture
  (0.22 before), and from nearer the same as before (0.18).
- **People throw their shade by lamplight** (`pastThem`, `intoThem`, `look`, `apartFrom`). No nose, no chin, no lip and no lock of hair threw any: by a street lamp a face was flat. Our rays to the lamps begin a finger's
  breadth before somebody, 8 mm off the skin and 6 mm more towards the eye, for the body that they meet is coarse, and in the hard edge of a shadow its facets would show. Of what stops the light under a nose three quarters lie nearer than 2 cm and
  the rest within 5 cm, and the rays began beyond most of that. And the hair around a head is in a structure that rays to lamps do not ask, as the engine's own do not. The lip under a nose had four to
  seven times what the lamp gives there, an ear under hair seven times all its light.
  The rays begin where they did, but the picture's own depth is asked before them, for the first 10 cm of the way to the lamp (`SHADE_REACH`), by the twelve looks that the ways of light around have. Those only count what a way goes into
  from its front, for they need the light of that side; with that rule the lip still had 2.4 times the lamp's light, because a way to a lamp goes into a nose from below and from behind. A shade may come from any side, so that rule is left out
  here, and what shows counts as 2 cm thick. Hair is no wall but takes as much as it is thick, a lock 1 cm, and from 5 cm on the shell of hair around the head says how much there is on the way (`hairOn`). Hair itself is asked
  as for the light that comes through it from behind (`hairSeen`). Where the picture says that it is dark no ray goes. Each look goes to another spot on the lamp, so the edge is as soft as the
  lamp is large, and a frame has about as much noise in it as exact light has with one ray to the lamp. The reference (`truth.hlsl`) goes by the same rule.
  A tile of 8 x 8 pixels knows from the last frames how much is seen of each lamp. Shades finer than a tile made it know less of the wall behind somebody too, and around their outline that got half as much noise again. So where a tile
  has both, only what is nobody tells, and people ask for each lamp that they choose (`apartFrom`).
  Where one of them is in the shade of a lamp that the wall is sure of, all of them in the tile go by their own rays alone (`shadedOf`).
  In the lab, on the made-up head by two lamps, all light as it was and as it is, by the exact light (1: right):

  | | near, lamp to the right | near, lamp left and high | whole person, lamp to the right | whole person, lamp before them and high |
  |---|---|---|---|---|
  | under the nose | 2.60 → 0.94 | 1.51 → 0.91 | 2.61 → 0.96 | 4.10 → 1.05 |
  | under the lower lip | 1.32 → 1.00 | 1.82 → 1.01 | 1.27 → 1.00 | 1.76 → 1.10 |
  | under the chin | 1.01 → 1.01 | 1.13 → 1.00 | 0.99 → 0.98 | 1.05 → 0.97 |
  | throat | 2.90 → 1.05 | 1.46 → 0.99 | 1.23 → 1.01 | 1.56 → 1.04 |
  | ear under or beside hair | 6.53 → 1.15 | 1.03 → 1.02 | 7.24 → 1.22 | 1.55 → 1.14 |
  | cheek | 1.02 → 1.00 | 1.02 → 1.00 | 1.03 → 1.01 | 1.04 → 0.99 |
  | hair | 1.68 → 1.28 | 1.50 → 1.19 | 1.51 → 1.29 | 1.40 → 1.19 |
  | cloth | | | 1.01 → 1.00 | 1.01 → 1.01 |
- **The engine's own rays to its lamps**: the lamps ours shine for are taken out of the engine's tiles before those light the picture, so the shadows it
  traces for them are seen by nobody (3.4 ms at night in a room at 2560x1440). Which lamps that are is known once our light is made, and `lampsTold` says it
  before the first of the traces, by the number of the engine's frame: those (`shaders/replace/raw/taken_lamps.hlsli`) write "lit" for such a lamp and ask no
  ray, but in the tiles that show its own bulb, where the lamp stays the engine's. It is so with the raw traces alone, that is with Ray Reconstruction.
  The bulb is what faces away from its lamp within 25 cm. Shades and awnings up to 80 cm from theirs were left to the engine too, a tile at a time: the pool of light
  on the awning of a shop ended in steps of 16 pixels, and beside them there was none, for what holds the tube was in the way of our rays. They are ours now, and
  a lamp up to 60 cm behind something thin (at 1 m no longer) shines through it without a ray, as it does for the engine (`inShade`).
- **What is left out**: the light the engine makes of its probes, its reflections, its gather of the light and the filter behind it (`LARP_PATH_CUT` takes the sum
  of 1, 2, 16 and 4 for these, to compare). The shadow maps stay: the haze reads them, and hair and folds are finer in them than in the structures. The rays of a
  quarter of the probes stay too, for the haze ("The haze's light from walls and streets"); what is behind them stays out, `noHits` tells it that they met nothing.
- **Where the rays' world and the picture part**. What stands on a floor has its foot a little deep in the floor of the rays'
  scene, which lies some centimetres higher than the one that is seen. A way down from there left the world from below, met nothing and brought in the sky: a bright rim around walls,
  mats and boxes. `fromFloor` (`trace.hlsl`) looks up from such a place if a way down met nothing, or a room more than 2 m below, and if the first face there is the back of a floor no more
  than 14 cm up, it goes once more from above it. How far up lies in the low four bits of the way's length (`hitAt`, `loadHit`). Relief leans some ways of a mirror into the surface
  itself: they go along it now (`aim`), without a ray they were black dots, others in each frame. A pixel that the row of rays had no room for has about what the cells there know in its
  mirror too, and no way is kept that found it dark. How far away what is mirrored is, for Ray Reconstruction, is the mean of how near it is: of two ways one of which ends in the
  sky half of ten kilometres was made. And the ground under shallow water fades where the rays' ground and the one that is drawn differ (`under`, `glass.hlsl`).
- **Water in mirrors** (`sea`, `path.hlsl`): rays go through water, so floors, cars and windows by the bay mirrored its bottom, or nothing at all where the rays' scene ends. Ways
  of mirrors, and no others, meet it now (`gSea`). It shows the sky and what stands around off its waves, the ground where it is shallow, its own colour where it is deep, and the sun's glitter
  behind one ray; a mirror's way down that meets nothing has the sea beyond, with the haze of 4.9 km before it. That takes rays of its own, so `shade` leaves it to `shadeHeavy`
  (`forLater`), which looks for what is mirrored in water and in varnish with one and the same ray, at its end (`lookOn`).
- **The hints' measure moves along** (`settings`, `hints`): what they know of the light at a place counts in steps of how bright the picture was in the last frame, so what is given
  back of the light that was cut went up and down with whatever else came into the picture. By how much such a step is another in this frame lies at 120, and all that is kept is
  turned into the new ones. Their boxes double in size 10, 20 and 40 m away; there each pixel takes the one or the other by dice, over half a doubling (`hintFar`), and goes by how far a place is,
  not how deep in the picture: a line went along facades with the camera.
- **The two sizes of a lamp**. Word 44 of a lamp's record is how large it is for its brightness close by, word 128 for its shadows: the engine's own
  rays to its lamps (`002e93a6cc2aa355`) take the second, no less than a centimetre. Ours took the first, up to twenty times as large, and many shadows indoors were a blur or gone.
  `lampKeep` keeps both and `shadowSize` (`stages.hlsl`) has the second. Byte 62 is how much of a lamp goes through what is thin, curtains and shades (`2561af9577c47289`): `sendsThrough`.
- **Light tubes**: a ray goes to any place on a tube by what that place gives (`onThisLamp`), and ends before its fitting, which goes all along it; right around one that throws no shadow in the
  engine none is sent (`builtIn`; the list of the lamps of a tile is sure to say which those are, `lampsKnown`). So nothing beside a tube is left to the engine any more but what turns away
  from it (`bulb`), and the steps of 8 pixels there are gone. What a tube's highlight shows is the place on it nearest to the mirrored ray (`alongTube`), not its middle.
- **Where a shadow begins**: rays start along the way to the eye, which the ray that found the surface knows to be free, and as low as the engine's (`startOf`). Straight out from a table they began
  within the rounded foot of a can, and a bright line ran between it and its shade.
- **Dots on dark water**: what a lamp lights on the far side of a bay is met by one ray in hundreds. It is no brighter than the brightest pixel beside it now (`waterMix`); windows and signs, whose
  streaks are made of nothing else, stay as they are.
- **Less work in the ray programs**: `colour` reads `hitAt` once and `loadHit` skips `foundAt` on misses; `glow` reuses the record header saved by `albedo` (`gHead`); `cellsFind` compacts active
  cells per wave; `hints` returns early on inactive hints and reduces across waves (`WaveActiveSum`); `weigh` skips highlights on tubes that lie entirely behind the surface; and `inOrder` builds its
  prefix sum in one wave.
- **Haze behind a mirror**: the engine lays its haze between the eye and the surface, so a skyline stood pale over water and dark in it. After the
  engine's last pass over its haze `airKnown` (`instead.hlsl`) looks at how much light that lets through, by a way's rise and length, and keeps the
  mean over the frames; `hazed` (`path.hlsl`) takes as much from what mirrors, varnish, glass and water show and adds the sky low over there,
  but only where the sky shines into that air: not in rooms, where a glossy door was blue with it.
  `air_near` and `air_far` in the log are what a kilometre takes, over 128 m and 1024 m. `LARP_PATH_HAZE=0` leaves it out, to compare.
- **Haze on the ways of light** (`theirs.hlsl`, `air.hlsli`; `airOn` and `aired` in `trace.hlsl`): the engine's picture of the sky has no haze in it. It lays its haze over all
  light from around, over the sky that its rays meet as over far walls. Thick haze takes most of a low sky's light and sends on its own instead, with a wide warm glow around
  the sun. Versions 13 to 15 had a rule of our own for that, and the first builds of 16 the sky as it is. On that sky paving in fog at noon had 0.86 of its light and too
  little of the warm part, walls in rain by day 1.57 times and metal under a roof 2.4 times as much as they should, for they face the sky low down. `theirHaze` works out
  once a frame, from the engine's own rows and pictures and for 64 heights, what a metre of haze takes and sends on, and how much of it counts by the way's length and by how
  far the place is from the camera. Each way of light then has two steps of it, 200 m and the rest, as in the engine. It holds for the ways of the picture's light, for those
  of the light cache and for the reference. Fog has 0.99 to 1.04 of its light since, those walls 1.13 and that metal 1.13 to 1.20. `path tracing: the haze on the ways of
  light` in the log has the rule's numbers, and what they leave of the sky at two places. `set path_haze off` in a scene leaves it out, but for mirrors.
- **The sky in mirrors** has the same haze before it (`skySeen` in `lamps.hlsl`), rough mirrors too, for the engine's own reflections have it (`06bb6e728c7c99bf`, there always
  in full). Up to version 16 a rule of ours made that sky darker by how light the haze near the camera is, so puddles had two thirds of the sky's light in rain and a fifth of
  it in a hurricane: wet paving had 0.8 of its light and the puddle in it 0.6 and 0.4. `sky_low` and `sky_high` in the log are the sky low down and overhead, without the haze
  before it and as mirrors see it. Near by, mirrored haze is as light as the haze in the picture instead of the sky low down (`airLight`, measured by `airKnown`, `haze_light`
  in the log, 0: nothing dense enough was seen), so fog between a street's lamps glows in a puddle too. Where haze hides four fifths of what the last picture shows, mirrors do
  not ask that picture, for what is left behind it is noise; their rays work it out. TO BE SEEN: the puddles in `docs/scenes/rain14.txt`. `docs/scenes/fog.txt` shows fog by
  day, at dawn and at night, `rain-and-fog.txt` rain and a hurricane by day.
- **Under cover** (`cover` in `trace.hlsl`): the last thing the engine does to the light from around is to take some of it off under roofs and awnings. It has a picture
  of the ground's height and one of where things stand above it, seen from over the city, and numbers for how much stays, in one colour near by and in another far
  away. Its lamps and what is mirrored keep all of theirs. That was in the gather that ours stands in for, so walls and doors under cover had more light with path
  tracing than without, the more so in rain. Now `noteCover` (`gather.hlsl`) writes down the numbers and where the pictures are, and `settle` and the reference go by
  the same rule. In the log `cover` is how much of that light the picture's places keep on the mean, `cover_rule` and `cover_ground` are the numbers.
  `set path_cover off` in a scene leaves it out. TO BE SEEN: walls and door in `docs/scenes/rain14.txt`.
- **What mirrors show** is mostly in the picture too, and that knows best how it looks: lamps whose glass their own bulb lights, windows of rooms far away, every
  material whose glow is not known to `colour.hlsli`. On a wet road at night these are nearly all there is to see, and they were missing. The decode for Ray
  Reconstruction keeps what the denoiser is given (`remember`); a mirror's ray says what it met and how far that is, and `shownThen` (`path.hlsl`) takes the light
  from the last picture if that saw the place, nothing before it and the side the mirror sees. The rest is worked out as before. The hints for the light's ways
  do not learn from it, for a lamp's glass is in it. The log has how many rays asked and how many had an answer (`mirrored`), `set mirrors_ask_picture off` in a
  scene leaves it out (`paths-mirrors.txt`).
- **That picture is the finished one** (`shown.rs`, `shaders/shown.hlsl`). What `remember` keeps is one way of light for each pixel, mostly noise, so a mirror
  showed the noise of the place on top of its own. Behind Ray Reconstruction a pass of ours puts what it made in the place of that, and beside it the whole picture
  as large as it is (`OFF_SHARP`, 33.5 MB for up to 4K): a mirror showed the picture before it was made larger, 1280 x 720 of 2560 x 1440, and its image was as soft
  as that. Where all four pixels around a place have it, a mirror takes it from the large one now. Each frame's camera is a part of a pixel beside the finished
  picture, another one each time. How far says the camera itself: its way through the middle of the picture is square to both sides if it is not. If Ray
  Reconstruction runs beside the next frame (`LARP_PC_RENDER_OVERLAP=1`) or did not run, what `remember` kept stays. `set path_clean off` in a scene: always.
- **Ways of light end in it as well**, where it shows something matte (`shownHere`; `remember_matte` in `rr_decode.hlsl` says so by the last bit of how far away the
  pixel is: rough, no metal, no varnish and no water on it, not at a slant). Such a place looks from everywhere as it does from the camera, so the picture knows its light:
  all of it, clean, and to the pixel, where the light cache has one number for a hand's breadth. It costs less too, for nobody has to find out what the thing is made of, and
  no way goes on from there. The ways of the light cache's own cells do it too: what bounces twice and more is clean then as well, and most of the ways that went on were
  theirs. Not taken: what glows and what is as bright as a lamp, for ways to those go out by themselves; one in four, so that the light cache
  goes on being asked for the place and knows it when the camera turns away. The log has how many ended so (`lit_by_picture`). `set path_shown off` leaves it out. The
  reference takes none of its light from there. TO BE SEEN and MEASURED: `docs/scenes/paths-shown.txt`.
  Lamps the last picture did not have, those on a ceiling behind the camera, were dark squares in windows: their glass gives off nothing by itself, the bulb behind
  it shines through. So where a sharp mirror meets a face with a lamp within 35 cm right behind it, and no other face between, that lamp's light comes through the
  face (`lens`). The light it throws is not touched, for there lamps are asked for by themselves.
- **Light that hardly shows rests** (`turnsOf`): each pixel sent a way for its bounced light in each frame, on a pavement in the sun as in a dark room. But in the sun, or right
  under a lamp, that light is a small part of what is seen and its noise a smaller one. The last picture knows how much it is there (`OFF_EVEN`, a mean over 8 x 8 pixels, beside the
  pixel's own light and the sun's) and how far apart its pixels are in it. Below 0.7 of all a new way goes out every other frame, below 0.35 every fourth, and in between the pixel
  keeps the one it has, as in the fast profile: but only if the pixels are no farther apart than 0.12 of all the light (0.06 for every fourth). How much light it is alone does not
  tell: a way that is kept makes no more noise from frame to frame but one that changes more slowly, and Ray Reconstruction takes the first away and lets the second through. A wet
  street at night in the light of its signs had 1.3 times as much of that. The lab, rays of the pixels and what strays over eight frames, with and without: street 17,700 of 43,100
  (.051, .049), evening 49,400 of 67,200 (.065, .064), night 45,900 of 65,000 (.096, .090), room 65,700 of 67,900 (.155, .154); the light the same to 0.002 in all four.
  Mirrors go on as ever (dull ones by turns with the pixel beside them saved 5 % of the night's rays and had 1.1 to 1.4 times the slow noise). `set path_rests off` in a scene leaves
  it out. On the card it saved 0.1 to 0.5 ms by day and nothing that can be measured at night, where 1 and 0.6 ms had been expected: of 32 pixels that are worked on together some
  always have a way, and the others wait for them. What it gives is a light with less noise from frame to frame for no time.
- **Cells one time in six**: of the light cache's cells that ways ask for, 48,000 are lit in each frame (`cellsFind`). When all ways asked them they were 300,000 on a street, so
  each had its turn every sixth frame. Now the finished picture answers most ways and fewer are asked; they have it as often as before and no more, and the rest is time. The lab's
  night lights 7,100 cells in place of 11,800, with the same light and the same noise.
- **What the engine keeps for mirrors**: the engine holds the pictures and colours of a thing that no camera sees only for as long as one of its own mirror rays met it
  in the last frames, and with path tracing none of these runs: things around the corner stood bare in glass. So each of our rays that meets a thing in a mirror, or
  something that glows, notes it (`wanted`, `trace.hlsl`), and beside the engine's own first mirror rays, whose bindings it shares, `tellWanted` (`instead.hlsl`) says so
  in the engine's own list, for 32 frames after the last ray.
- **The engine's own rays through glass** went on although ours draw over all its glass: 0.4 ms on a street. The tiles they run in are emptied (`noPanes`, `pane.hlsl`).
- **What glows** (`signs.hlsli`): neon, screens, lamps along a sign and lit panels light what is around them. One ray in thousands met such a thing and was then worth
  thousands: noise, or, past the bound on what one ray may bring, light spread evenly over all the place. So what rays meet of it is kept: a spot is what glows in a
  box of a metre (two from 20 m on, four from 160, eight from 640), as the ellipsoid that holds the places found on it. (The boxes were as large as eight cells of the light cache
  there, 16 m at a distance of 90. All signals over a crossing were one spot with the lamps beside them, one way in a hundred through that met any, so it was given up as
  one that gives nothing: of their long green and red gleams on wet asphalt there was none but in puddles.) Each place that has a hint keeps the 24 spots that give the most there and
  learns what really comes from each, so one behind a wall gets next to no ways; one that a way met by chance comes in at once. Up to half of the ways of a
  pixel and of a cell go to spots, evenly through the ellipsoid as it is seen from there. No light is asked for by itself: such a way brings what it meets, as every
  other, and counts by how likely all sorts of ways together were to take it. So nothing counts twice, what has gone, moved or gone out costs noise and never
  light, what blinks is as bright as it is right then, and what no spot covers is found by chance as before. Only the first stretch of a way is sent so;
  glass and where ways go on do without, and the haze has ways of its own (below). Tried with the programs' own code on a processor (a street of 96 signs, 72 of them behind walls): the
  same mean, a ninth of the variance. The engine's lamps beside many signs shine as well, as they do for the engine's own bounced light.
  *Rough mirrors* send up to half of their ways there too (`Lobe`): wet asphalt at night shows the lamps of the street as wide bands of glitter. Its ways met a bulb
  once in thousands, and the bound on what one may bring took all but a tenth of that away. Most of what a wet road shows is known to the last picture alone, for the glass
  of a street lamp or a headlight gives off nothing for our rays: such places are spots as well, 32 times brighter than usual and more, but for mirrors only
  (`SHOWN_ALONE`), or the light all around would be sent to lamps that it asks for anyway. Each hint keeps the 16 spots of both sorts that stand out the most in the mirror
  of its place, by how the pixels there mirror (below): a street lamp far down the road gives next to no light here, and yet its gleam is the brightest thing on the
  asphalt. In a list for both it was one of 490 and never came in. Each spot counts by how much of it stands in that mirror. Those the mirror's own ways find by
  themselves one time in four and more are left to them bit by bit, so a smooth mirror sends none and shows what it showed. There are no more rays than before. The
  bound goes up by what the spot in that direction is known to give, and is none for what the picture shows in a smooth one: a lamp in a puddle, in car paint or in a
  pane is as bright as it is and not grey. Tried with 400,000 ways each on roughnesses from 0.1 to 0.45 seen from flat to steep: the same mean as without spots and
  without a bound, a fifth to a fortieth of the noise.
  *A lamp's glass and its highlight*: the title makes the highlight of each lamp as strong as if it shone with a strength of 1, and leaves the rest to its own rays that
  find the lamp. So what a dull mirror's way finds of a lamp, its glass and its holder, counts as for any other thing, in the reference as well. On 28 December both were
  left out as far as the highlight had them (`highlightHas`, `ownLight`), first by a highlight taken for whole, which left a wet road under street lamps a quarter of its
  sheen, then by its real strength, which is next to nothing for all but the weakest lamps. Without it `shade` holds 91 values at once and not 134, and is a sixth shorter.
  *What is lit from close by* was too dark in all ways that bounce and in mirrors. A way that ends right beside a lamp is a rare white dot, so the lamp was taken to be
  farther away, by as much as the way is wide; but the wall kept how little it faces a lamp right before it, and got next to nothing: of a lamp 2 cm before a wall, for
  a way that knows 20 cm, a seventh. Now the lamp is lifted off the wall by that much instead (`lifted`): it faces it then, no place is brighter than before, and
  the wall gets exactly as much light as the lamp sends its way, whatever the distance. In mirrors it goes by how dull they are, and a smooth one shows the wall beside a lamp as
  the eye would see it.
  A lawn mirrors in each blade another way, and a hint keeps what stands in the mirror of one of them: what a way met that is a spot the hint does not keep may be as
  bright as it stands in that mirror (`lobeFound`). The gleam of a neon tube in the grass at its foot was cut to a thirtieth before.
  A spot's brightness is kept up to 65,000 times the picture's usual (`SPOT_MOST`). It was 4000 at first, enough for signals and neon. The glass of a headlight at night
  goes far beyond that, and the bound, which goes by it, took most of its glitter off the wet road before a car, where the beam itself no longer falls.
  And *each pixel remembers the spot that its mirror's way met last* (`OFF_OWN`, 4 bytes a pixel), and the tiles around ask it for 32 frames. A curb, the side of a bus
  and the blades of a lawn face many ways, and the hint has its spots for one of them: of a traffic light in wet asphalt a third was left, and on paint it was single
  white dots, once in a hundred frames a full hit. The memory only says where to look, as in ReSTIR, and each way counts by how likely it was.
  Up to 28 December nobody read it: the tiles ask only if there are spots at all, and their number is counted anew late in each frame (`signs`), so `aim` always saw
  none. All that is measured above was found without it. The numbers of the last frame are kept now (`OFF_SPOTS` + 8). TO BE SEEN: more gleam in wet asphalt and on
  paint, `streak` against `streak-truth` of `paths-glitter.txt`, and what `aim` takes at night.
  *For which pixel a hint keeps them.* Each frame another one says how the place mirrors, and wet asphalt faces a little everywhere: what stood in the mirror of one had
  no place in the next one's, so each frame put out what the ones before had found, and the wet road by a bus stop had 0.42 of what it should mirror. A spot counts for
  as much now as the best of the pixels had of it lately (`SHOWN_KEEP`, `nearBest`), there is room for 16 instead of 8, and a hint looks each frame at the list of
  one beside it, for both sorts of spots (`nearPick`), so a road that comes into view has its gleam within some 30 frames.
  A hint that has some does this every other frame: what its ways are told meanwhile adds up. Tried on a processor with 140 lamps, signs and windows
  along a street, seen in ground of roughness 0.2 to 0.55 whose pixels lean by 3 to 15 degrees: the lists held 0.33 to 0.54 of all glitter before and hold 0.77 to 0.89 now.
  Rough things have one way for their light and their mirror, and where that goes the light alone decides. The headlights of a car 60 m down a wet street give next
  to no light on the ground before us, and yet they are what it glitters with: a tenth of that was left on rough asphalt. So where more than a tenth of a mirror's
  ways would go to spots, a rough pixel has a second way for its mirror in that frame, like a smooth one (`TWO_FROM`, `aim`, which leaves word of it in `OUT_TWO`).
  `set path_signs off` in a scene leaves it out (`paths-signs.txt`); `glowing` in the log is how many spots there are, how many of the picture alone, and how many ways went where one is.
  *Eight for a tile*: each pixel weighed the 24 spots of its hint for the light and 16 more for its mirror, in `aim` and again in `settle`, by day too, where one way in a hundred
  goes to a spot. Now each tile of 8 x 8 pixels takes eight for each of its two hints for the light (`tileChosen`): those that give the most at one of its places, by chance
  among those that are nearly alike, others in each frame, and none at all where all of them together would get no way. For its mirrors it takes eight in all
  (`tileShown`), from those both hints keep for that and from what 32 pixels up to 13 away remember. `aim` leaves word of them (`OFF_NEARBY`, a byte a pixel) and `settle`
  goes by the same, so a way still counts by how likely it was to be taken and the mean stays what it is.
  *Neighbours share what their mirrors' ways found* (`glitter` in `stages.hlsl`, `path_glitter` in a scene). A lamp stands in rough wet asphalt as a long streak of glitter.
  One way in tens finds it, and is then a hundred times as bright as the streak is. The light was there: the log had 0.7 to 0.9 of the reference's. But DLSS takes such lone dots
  for noise and throws them out, and on the screen a wet road at night had a third to a half of its gleam. A denoiser's mean is closer to that of the logarithms, so
  what counts is how even the light is that it gets. Now all pixels of a tile ask the same spots, each as often, whichever way they face; each writes down what one way of
  its mirror found (`OFF_GLITTER`, 16 bytes a pixel), light or none; and each takes the ways of four pixels up to 10 away (in a picture 720 high) beside its own (of eight
  at first, for twice the time and at most a quarter less noise). What a way found lies at its end: it counts by how much of it this pixel mirrors to the eye, over how likely the pixel that sent it and this one
  were to go there (Veach's rule, for each of them and this one, with an equal part of each pair's light). Those
  not on the same surface are left out, and so are ends that are less than four times as far as the pixel is, where the one may see what is hidden from the other. Tried on a
  processor with lamps, signals and headlights in wet asphalt: the same mean within 0.02, a third of the noise, and 0.78 to 0.89 of the light is left in a mean
  such as a denoiser makes, where a lone way left 0.1 to 0.44. At first it had one sum for all nine: each was asked about the end of every other, 81 times for a pixel and not 25, and that cost
  0.7 ms by day and 1.4 ms on a wet night (`cost15`, 28 December) for at most a quarter less noise. On the card that first one also took the light away: what the ways
  of a film of water found was not written down (they carry another number than those of the ground below), only that there had been a way. A wet road had 0.11 of the
  reference's light with it and 0.36 without, in thin broken lines, and by day squares stood on it where some tiles shared and others did not. With chances of its own for each pixel it did not work: the same mean, but rare ways that counted for hundreds.
  *And that every other frame* (`turnsAt`, `Place::waits`, `GLITTER_TURN`): since `glints` has the spots' light by formula, those second ways are left with the rest, a third of all
  the picture's rays at night in the rain. A pixel sends its own in the frames in which the way for its light rests, so it has one ray in each; in the others it takes what the four
  around found, the first of them right beside it, and how far away that is, for the denoiser. TO BE MEASURED: `paths17a`'s night, 0.3 ms expected.
  *So does the film on wet ground* (since version 17): it sent a way of its own in each frame on top of the one below it. In the lab's avenue under water, held and driven through, the same light
  within 0.02 and the same noise as with all of them.
  *What glows is mirrored without chance* (`glints` in `stages.hlsl`, `path_glints` in a scene). With each pixel's ways going to what stood in its own mirror ("One's own" below)
  the raw light of that road was whole: 0.98 to 1.03 of the reference's, and 1.0 in the red hand's streak. On the screen that streak had 0.64 and the street lamp's 0.67 to 0.72
  (`paths17a`, 28 December; 0.4 and 0.5 before). For the glitter is the grain of the stone, and in the reference it is the same in every frame; ours came and went by which pixel's way
  had met the lamp, and Ray Reconstruction keeps the first and takes the second for noise. But all that has to be found by chance is how much light of a sign gets to the ground
  there, by what stands between, and that is nearly the same for all of a tile: what differs from pixel to pixel is which way its grain faces, and that is known. So the ways of a tile tell together how much
  comes from each of the eight spots it asks for, the tile remembers that for up to twelve frames (`OFF_FLUX`, 128 bytes a tile; taken along with the picture from the nine
  tiles around), and each pixel has the light of all eight in its mirror by formula, the lobe taken for wider by an eighth of the spot's own width. `glitter` has only what is
  left: ways that met no such spot. (Light by a formula and what hides it by rays: Heitz, Hill and McGuire 2018, "Combining analytic direct illumination and stochastic shadows".)
  A mirror that shows what is on the sign, a puddle or a wet car, finds it by its rays as before (`FLUX_LEAST`). A tile keeps the spots it had, so that what is known of them stays;
  where lights change it remembers less, and one that no ray has met for four frames is out. The same sums on a processor, with asphalt of roughness 0.15 to 0.35: a pixel strays by 0.03 to
  0.08 of its light from one frame to the next and not by 1.2 to 2.8 times it, a mean of logarithms, as a denoiser's, keeps 0.96 to 0.99 and not 0.1 to 0.3, and the formula is within
  0.02 of the integral, 0.12 where a sign is as wide as the lobe. TO BE SEEN: `streak` in `docs/scenes/paths-glitter.txt`.
  *What a tile knows of a sign counts by how many ways it sent there* (`FLUX_SURE`, `fluxTold`), no longer by for how many frames it asked. A drive at night (28 December) ended with
  magenta patches as wide as a lane on the wet road, from a neon frame on a tower half a kilometre away that is thirty pixels large. A tile that sends one way in ten thousand to a
  sign was taken to know as much of it as one that sends every fifth, and when that one way met it, it stood for all that never went: a thousand times the light, for seconds, and as the
  tiles around take it over, for a patch of the road. Now each way brings no more than the sign has as it is seen from there, twelve have to have gone before the formula is used, and the
  signs asked less than that are left to the mirrors' own ways. How likely a way was has all spots in it that lie before each other (`shownMet`), not only the one it met: the pieces of
  one neon frame each counted as if the others sent none. And what it brought has the name of the spot it met (`shownPlace`) and not of the one it was most likely sent to.
  *And what it knows is how bright the sign is*, on the mean over the ellipsoid it is seen as, and not how much light of it lies on the ground. Down a street a tile is ten metres long:
  its near end lies right below a sign, and at its far end that is mirrored, with a tenth of the light. The mean of the two made a sign's streak half as bright again as it is.
  Both were found and measured on GitHub's computers, in a scene made for it: a wet street with twenty-four neon signs, two red hands, a green light and that tower, through which the
  camera flies; what the road mirrors of them is worked out for each pixel beside it. The road had 1.67 of that light at first, a fifth of it in patches that belong nowhere, up to 39 times
  as bright as the road is on the mean. It has 1.09 to 1.14 now, with a twentieth in patches (rays alone: 1.08 to 1.12). A tile on new ground, whose hints know nothing yet, goes on with the signs
  it had: it asked for none before, and 18 tiles of the first picture there had a hole in the light for a frame. TO BE SEEN on the
  card: `p15-neon`, `d3-night-paths-16s`.
  *What all tiles know* (`OFF_POOL`, 64 KB). Twelve ways are soon together where a tile sends every fifth to a sign, but one that sends one in a hundred, for there is little of that
  sign's light there, never had them while the camera drove. It was left to the mirrors' own ways, and the lone pixel whose way did meet the sign had a hundred times the light: a green
  dot, of which Ray Reconstruction made a cloudy patch 20 to 40 pixels wide on the near road (`p15-neon` on r76). But all tiles together send hundreds of ways to each sign in each frame. How much a way
  brings on the mean is kept for each spot, and a tile goes by that until it has found some six times itself what there is (`FLUX_FINDS`); from then on by its own, so what stands
  between is noticed. The word of the hints (how many of all ways to a sign saw it) was tried for this first and was up to three times too bright on new ground. In the
  street with the neon signs, crossed at four metres a frame, lone dots went from 1683 to 899 pixels of a million and from 0.07 to 0.03 of the light, patches from 1.1 to 0.2 a picture; at one metre a frame dots went from
  1204 to 905, and the light is 0.95 to 1.05 of the exact in all of them.
  *A signal that changes* (`spotHue`, `signs`). All lenses of a signal are one spot, and what the tiles know of it forgets half in twelve frames and more: after a change from red to green the
  road under it was brown for a second. Each spot keeps the colour of its last ten finds now beside that of the last sixty. If the two are farther apart than its finds stray by
  themselves, which they do on a sign of many colours, it has changed, and every tile hears of it in that frame: how much of the spot's light comes there stays, the colour and how bright it is
  are the new ones, and it counts for little against what is found from then on. In the
  lab red and green of all signs change places in one frame: before, red still had 1.23, 1.19, 1.16 and 1.18 of its light in the four frames after that; now 1.18, 1.08, 1.03 and 1.04.
  *A sign that comes nearer* (`gsFluxIs`). Spots have larger boxes farther away, so a sign that comes nearer than 20 m (or 160, or 640) is another spot from that frame on. For as long as the
  tiles remembered the one it had been they had it twice: the road of that street was up to 1.47 times as bright as it should be for eight frames when the camera passed there. Now each
  spot knows which one it was before, of the two only that is there which a ray met last, and it has all that was known of the other. And all of a sign turns from one size to the
  next in one frame, by how far away the larger box is that it lies in and not each ray by itself.
  *The grain of the ground goes into the finished picture* (`grained`, `OFF_SPARKS`, `sparks_out` of `rr_decode.hlsl`, `sparks.rs`, `shaders/sparks.hlsl`). With the ways' chance gone the grain
  of the stone itself is what is left: each pixel of asphalt leans another way, one in ten has the light of ten, and which one that is changes with each picture's shift, so Ray Reconstruction
  takes it for noise. It is none. Two ways to make the denoiser keep them were
  tried first and are gone. *The mean of nine stones* with three tenths of a pixel's own (r76) and *what the grain of a place mirrored over eleven frames* besides (r77) brought the light of the red
  hands in the road from 0.44 to 0.54 of the reference's and from 0.60 to 0.68 as shown on the screen, but the dots stayed away, the dark road between had half of its light, and nine stones for each of a
  tile's signs and lamps made "mix" 0.4 ms dearer by day and 0.8 ms on a rainy night. So now the picture is given what ground *without* grain would mirror, one that is as much rougher as the 25 stones around lean: that
  is smooth, comes from a formula and stays, and there is nothing in it to be taken for noise. Beside it goes how many times as much each pixel's own stone has of all that is worked
  out by formula, the signs' light (`glints`) and the lamps' (`lampGives`), for red, green and blue. The pass before Ray Reconstruction makes of it which part of the picture that is, by the surface's own share and
  the haze before it, and when the picture is made a pass of ours multiplies each of its pixels by the mean of what its stones had over the frames, each of which hits another spot. That is done in the
  finished picture, four pixels to one of the light's: on the mean ground has what its stones have, however wrong the smooth ground is. While nothing moves the mean goes over three
  rounds of the picture's shifts; it follows the ground as the camera moves, by a curve that keeps dots sharp, over 64 frames and fewer the faster it goes, to 32, and the dots run into streaks then as in a
  photograph that is taken while driving. What is kept is no light: a signal that changes changes at once. Tiles without such ground write nothing. Mirrors and bounced light take the picture without the
  grain. It takes 30 MB for the two pictures of the mean at 2560x1440 (the 17 MB for each pixel's stone were there before, for the eleven frames). Without Ray Reconstruction the grain is in the picture as before all this. `set path_order 1024` in a scene does that too, to compare. TO BE SEEN on
  the card: the road at the camera's -663 -73.7 3.9 -3 0 (`p12b`) and while driving (`p15`).
  *It hardly came back on wet ground up to version 0.17.1.* The pass before Ray Reconstruction took the picture's share of the mirror from the asphalt below, not from the film of water on it that the
  rays are mirrored by: about a tenth. In a wet road at night (`p31e`, 22:00, -663 -73.7 3.9 -3 0) the smooth ground had 0.64 to 0.69 of the exact light near red signals, the same with its grain 0.88
  on the mean, and the finished picture 0.50 with and 0.48 without what should bring the grain back. Now it goes by the film, as the title's own rays do (`film_mirrors`, `rr_decode.hlsl`).
  *What Ray Reconstruction loses comes back with it* (`lost`, `KNOWN_FROM`, `LOST_MOST`, `given` of `sparks.hlsl`): the other part, 0.48 of the light where it was given 0.67. Where at least half of
  what a pixel was given is worked out by formula (all of it from 0.85 on), there is no noise in it, and its mean is what the picture should have. That is no matter of stones: each 8 x 8 pixels sum up
  what they were given and what was made of it, the mean of that goes over 24 frames, and it goes over evenly from one tile to the next, up to three times. On the card (`p31g`, standing still) the light
  near the left red signal went from 0.51 to 0.70 of the exact light, near the right one from 0.52 to 0.68, on the ground below the left one from 0.47 to 0.65; the left lamp only from 0.43 to 0.46.
  *And with all of it there, what was wrong in motion showed too.* The first form took the loss for each pixel by itself, into the same factor as the stones. Three things came of that on the card: a
  tile that missed a lamp for some frames as the camera went by was a black square, for the factor remembered it (the denoiser does not show it: now light that it has too much of is left to it,
  `LOST_LEAST`); black and white dots of a pixel all over moving ground, for the curve swings beyond the pixels around a dot, more with each frame (now it is held between the four around it, `before`);
  and too much of single frames in a mean over 10 to 24 (now 32 to 64). Reckoned on a made-up street of dots (four speeds) the mean of the light stays within 3 %, and the noise is 0.29 to 0.43 of the
  light instead of 0.66 to 0.71 while it moves and 0.24 instead of 0.35 while it stands. What is darker than a quarter of what was given there is something else, a leg or a post before the ground, and is
  left alone, so that it has no bright rim. On the card (`p31i`, a crossing from which the camera drives, stops and drives back) there was no square, dot or rim in any picture, and the light was 0.69 and 0.65
  of the exact near the red signals, 0.54 below the left lamp. To compare in a scene: `set path_order 4096` takes the share of what is below, `2048` leaves out what Ray Reconstruction loses, `6144` is as in 0.17.0.
  *What glows and stands on no list* (`restFirst` to `restTold` in `stages.hlsl`, `OFF_REST`, 64 bytes a tile). An avenue at night has a hundred lamps down the road, and wet asphalt mirrors each of them
  all over the ground before one, faintly, by the few facets that lean so far. A tile knows eight. The others were left to the mirror's own ways: one in two thousand meets such a lamp
  and brings ten thousand times the light around, and the bound took nearly all of that. By the log the near road on a rainy night had 0.58 to 0.70 of what the reference mirrors there (`v12b`, r78). (The reference
  shows that light as lone dots, a hit each in 125 ways, evenly over tyre marks and ripples: chance, and not the grain of the stone, for which `p12b` and `u12b` were taken at first, whose references had
  used the same chances. And the picture's curve makes light in dots look about twice as bright as the same light spread evenly, so on wet ground the log's table `mirrored` counts and not the pixels.) Now what the
  ways find of such lamps, whole, and what the bound takes of what is on no list is put together over 7 x 7 tiles and some hundred frames, and each pixel has its part of the mean, by how much its
  facets send far off the way that it mirrors: the square of how wide it does. So many small lights, each far off that way, are one even glow in the ground, and no stone shows any of them. The neighbours' ways leave out
  what is on no list of the pixel's own tile (`isCrowd`), and what the bound takes of a listed sign is let go, for `glints` has that light by formula: both would count twice. In the lab, an avenue of 82 lamps, signals, headlights and signs whose light in the ground is worked out for each
  pixel beside it: the middle of the road had 0.76 of it and has 0.99 to 1.02 now (0.91 to 1.09 in its parts, over three runs with other chances), with half of the lone dots. Under a film of water it had 0.78 and has 1.16
  to 1.21, as much as the ways alone bring there without any bound (1.18). TO BE SEEN on the card: `p12-shown-night-b`.
  One find counted for 65,536 times the picture's usual light at the most, for the sums are whole numbers. The headlights of a car that comes towards one are 160,000 times as bright as the wet road and
  more, so the near road had 0.67 to 0.84 of the exact light that is mirrored there, by the log's table (`p31g`: the brightest thing around was 165,527 times as bright), and less before a car. It is
  4 million now (`REST_BRIGHT`). TO BE SEEN on the card: `p31k`.
  *Dull water has a ray too* (`TOP_DULL`). Water or varnish rougher than 0.55 had none, took the light from around for what it mirrors, and gave no grain to the finished picture. In a wet street the thin
  water in the tracks of tyres is as dull as that, and so they lay as dark strips with lone dots across every reflection; the exact light has none (`p31g`, below the left lamp: the road there had 0.46 of
  its light when all around it had 0.65 to 0.70). It is 0.8 now. In the lab, the neon street under water that dull: 6 to 10 tiles of 280 without their light in every frame before, none now, and
  the road mirrors as much more than the formula says as under clearer water (1.34 and 1.31; 1.21 before). Wet ground between those two has one ray more a pixel.
  *Who has a place among the 4096 spots* (`spotSeen`). On a rainy night all of them were taken (`glowing=[495, 3601, ...]` in the log of `p31` and of every night before it), 3600 of them by glints of the wet
  road and of drops that some mirror showed. A new spot took the place of the one of its four that nothing had met for the longest, so a signal far down the road, which a ray meets every tenth frame,
  lost its own each time: no tile had it on its list, and its streak was a few lone dots, which Ray Reconstruction takes for noise. By the log the ways brought 0.96 of the light of a signal in the road, and
  the finished picture had 0.52 of the left one and 0.64 of the right one, 0.43 of a street lamp and 0.33 of a car's headlights (`p31c`, 17's first build). Now the one makes room that counts for least, by
  how bright it is and by how long nothing has met it, and one that is still met does so only for what is eight times as bright. What only the picture shows has to be 32 times as bright as usual to be
  a spot at all, and not 8: up to 100 times as bright the bound takes nothing of it, and it needs no ways of its own. On the card that brought the left signal to 0.53, the right one to 0.56 and the lamp to 0.48
  (`p31d`): what was still short was lost behind the ways of light, see "It hardly came back on wet ground" above.
  *Ground that comes into sight* had squares of 8 pixels, and was up to 1.45 times as bright as it is for seconds after the camera had gone backwards. A sign that crosses 20 m or 160 m is another spot
  from that frame on (`spotSize`), and both names stood on the tile's list for four seconds. What a tile finds under the old name is nothing, and `fluxLast`, which looks for what is known of a spot
  under the name it had before, put that nothing over what was known under the new one in every frame: the tile went by 13 to 24 ways where it had sent hundreds, and by what all tiles expect of such a sign
  for the rest. Now the old name counts only for a tile that does not know the new one (`fluxHas`); a spot that no ray has met for 8 frames makes room on the list (`SHOWN_GONE`), for each car that
  drives by leaves one behind it with every metre; what the ways find of a sign that has just changed its name is the old one's until the new one is on the list; what glows on no list fades by how far the
  eye has gone, in parts of how far away the ground is (`REST_TURNS`); and tiles beside each other agree on their lists: one lane in four asks what a tile around has on its own, and chance favours the
  same spots in all of them (`tileShown`). In the lab, a wet street with neon signs, lamps and a tower far away, the light of the ground beside a formula's: after a flight backwards 1.42 and now
  1.17, after one of 3 m a frame 1.44 and 1.20, after a stop at once 1.51 and 1.04; steps between tiles against steps inside them 1.14, 1.22 and 1.12 and now 1.03, 1.08 and 1.00; tiles without
  any light in the fast flight 12 in a hundred and now 7. (The formula leaves out what lit walls add, so a little over 1 is right.) In the first frames after a stop the road
  mirrors 0.90 to 1.13 of what it does a second later. TO BE SEEN on the card: siren80b's flight backwards.
  *A stud in the road made a dark square of 8 pixels* (`gsLeansPick`, `TILE_LEANS`). Which lamps a tile asks for goes by one of its pixels, each frame another, and by a second one where a part of the tile
  lies on something else. A road stud is 2 cm high: it lies on the same as the road, but leans to the lamps another way. When the one pixel was on it, all of the road in that tile had none of its lamps for
  that frame. Standing still that is a small part of the mean; while the camera moves it was seen (`p31i`, two squares at the foot of a stud). Now a pixel that leans away by more than 14 degrees is the
  second one. In the lab, a wet neon street with studs passed at walking pace both ways: of the tiles with a stud 0.36 and 0.41 in a hundred had less than half of their light in a frame, now 0.20 and 0.23
  (0.29 where as many pixels are left out and no stud is there). TO BE SEEN on the card: `p31k`, the way at its end.
  A lone way to a sign counts for no more than the brightest around by now (`GLITTER_BOUND` 1, 32 before): in that street the dots that stand by themselves went from 2018 pixels of a
  million to 544 with 2 and 114 with a half, the light from 1.14 to 1.07 and 1.05 of the exact, and what the other scenes mirror stayed within 0.0004 of itself.
  Before that the lone dots were shared out among the pixels around (`dots`, tiles of 16 x 16). On a processor that kept 0.81 in the mean of logarithms where 0.31 was left, and on the
  card (`cost16`) it took the streaks from 0.66 to 0.5 and from 0.6 to 0.4 and made smooth veils of them. It is gone.
  Two lamps in one spot stay poor, for ways go between them, so what only the picture knows has boxes half as large (`spotSize`): the two headlights of a car are two.
  How bright a thing is to a wide ray is the mean of its picture, but over no more than its triangle (`glow`): signals, lamps and small signs are parts of a sheet of
  pictures, and the mean of the sheet is not theirs.
  Which kinds glow, and how, is known from the engine's resolve programs alone (`GLOWS` and `shinyPaint` of `colour.hlsli`, where those are named that do not
  or are not known). Those programs let what glows go dark where its base is clear only if the material is cut out by that base at all (bit 8 of its first word), and where
  the base tints the glow it does so in the colour of its palette; without the two, things whose base is clear, or that wear a palette, gave rays no light or another one than
  the picture shows. The reference goes by the same rules, so it cannot tell such a mistake: `glows` in the log does, which has each of them, and what is as bright as a lamp
  without any rule, beside what the last picture shows in the same place.
  *Windows with a room behind them* (materials 64, 178, 220 and 288; `rooms.hlsli`) were black for the rays: a shop front in a bus window, or behind the camera, was
  dark. There is no room. The engine's programs send the look on through a box behind the pane, whose size the corners of the pane say, and take what it meets there from
  a picture of a room for all directions, and the room's light from another one like it; ours do now what they do, with the flat people behind the glass, curtains, frames
  and the tint of the pane. Which rooms are lit, how strongly and in which colour is the choice that the main picture's programs make
  (`larp-shader/src/emit/window_rooms.rs`, from larp-more-better #437 and crsN/crsn-nightlight-fix), by the same numbers, so that a mirror shows the same rooms lit; the
  evening's date for it comes with the settings. (The engine's own rays have another one, by lamps that only its rays meet.)
  Left out are how a thick pane bends the look, letters and frost before it, and daylight that falls in.
- **The haze's light from walls and streets** is the engine's own near by. It sends rays from 32 x 16 x 64 places before the camera, with path tracing on or off
  (`36f04a4ed0ad1d9b` and `b80cd30e37e3fa05`), and its march through the haze takes the light around each place from there; only behind them it has the sky's alone. Ours
  (`fog`) was added everywhere, as if there were none: fog by day and at dawn was a fifth to a third lighter with path tracing than without. Now it counts only behind
  the engine's own (`oursInHaze`, by the engine's own two numbers for where that ends), and nearer cells send no rays. `haze_theirs` in the log says how many metres that
  is.
  Those rays find their light in a store by place, five grids around the camera, and the engine keeps a cell of it for 64 frames after a ray that may ask for it ended
  there. The haze's own may not: they only read. Those of the probes and of the mirrors do, and path tracing had left both out, so more and more of the haze's rays
  found nothing and fog at dawn had an eighth less light than it should. Now a quarter of the probes send their rays, others in each frame (`noProbes` in
  `instead.hlsl`; all of them take 0.13 ms at 2560x1440). `docs/scenes/paths-air.txt` measures fog in play, for in a world that stands still nothing is
  forgotten and the exposure goes astray.
- **Light in the haze, finely** (`mist.hlsl`, `mist.hlsli`, the last part of `instead.hlsl`). What the engine has of the light in its haze, it has well: it marches through
  it for every fourth pixel, with the sun's cascaded shadow maps at each step, the clouds' shadow, the sky, and each lamp's beam, picture and noise. The sun's shafts stay
  its own for that: no grid of ours is as fine. But next to none of its lamps has a shadow map, so they shine in the haze through walls, cars and people, and what
  glows gives the haze nothing. Our own light there, what bounces and what glows, lay in 64 x 36 x 24 cells (`fog`). Beside those is a finer grid now, a column for
  8 x 8 pixels of a 720p picture, 160 x 90 (240 x 108 in the larger size), of 64 cells from half a metre to 140 m; a quarter of the columns get new rays in each frame,
  and what comes into sight at once.
  - *Lamps*: each cell adds up all lamps that reach it as the engine does (cone, bounds, doors, its phase function), picks one by its share and sends one ray to it.
    What that finds blocked is kept as a share for red, green and blue. Before the first of the engine's 32 passes over its lamps in the haze `mistBefore` keeps what is
    there, behind the last `fogLight` knows what they added, and takes the blocked share off that. So no lamp counts twice, beams and noise stay the engine's, and
    where nothing is in the way nothing changes and nothing is noisy. Only as much is taken as our own sum of the lamps accounts for (within a quarter): one that is not on
    our list stays. A vehicle's own body, 1.2 m around its lamp, takes nothing. `mistLamps` does the same to the volume that glass and rain read.
  - *What glows*: each column keeps the 16 spots that shine the most into it and looks at 48 of the others by turns; each cell picks one by what it promises there and
    sends one way to it. `fog` leaves out what is of a spot, by where that lies and not by from where it is seen (`spotHit`), so the two never count the same. `fog` itself
    sends its rays as the haze scatters, with the engine's own number for how much it does so forwards (`forward`; `haze_forward` in the log).
    Each cell chooses among those 16 and a third of the 48, another third each time, each of them for three: the same light for half the work.
  - *Where it is kept*: the cells belong to a camera of their own, and are laid out anew only when the picture's camera is half a cell away from there. Laid out in
    each frame they got softer each time, for the picture shakes by parts of a pixel. A jump of the camera, a rest or a new size of the picture forgets all; a lamp that goes
    on or off and a passing car's light are taken as they are at once. `mistSums` adds a column up from the eye on, for the engine's own camera of that pass, and
    `fogLight` and `fogSlices` read those sums. (All 64 threads of a column do that together, eight cells each and then the eights: one of them did it for all, 64 steps that the others waited for.)
  - Tried with the programs' own code on a processor (a wall, somebody, three lamps, two signs or a wall of 67) against all lamps with a ray each and what glows
    found by chance: the lamps' light and what is left of it the same within a thousandth in all cells but the lamp's own, what glows within a hundredth, but a tenth
    less within a metre of a sign. The share that is taken strays by a hundredth in a still picture and by 0.03 to 0.05 for who walks.
  - Light that is scattered more than once is not ours: the engine has a table and even light for that. 38 MiB of the card's memory, 70 in the larger size.
    `set path_fine off` in a scene has the coarse grid alone, as before (`paths-haze.txt`). `haze_lamps` in the log: the light of the engine's lamps in its haze, how
    much of it was taken, and what ours adds.
- **Metal and gloss behind the first surface**: what a bounced ray or a mirror's ray met was matte, but for car paint: chrome in a mirror was grey plaster. The
  title's own resolve programs say how each material shines, and `rules.hlsli` has that beside its colour (`SHINES_AS`, `FINISHES`, `LAYERS_SHINE`): one picture of
  the material says how much of a metal it is and how rough, and `materials` notes what the title's shading adds to that. It costs one more look at a picture for a
  ray (`finished`, `gAsks`). Where a way of the picture meets something first, `meet` and `onward` (`path.hlsl`) then split the light: metal spreads none, all
  else what its mirror leaves (`glossWhole`); the sun and the lamps stand in it as highlights, made of the same shadow rays (`glint`, `trace.hlsl`), and the way that
  goes on is chosen between what is spread and the mirror, by how much each sends on. What a mirror shows and is smooth sends that way on as a mirror, to the last
  picture, the sky or the light cache; what is duller takes how light it is there. One thing is not true: nothing is taken for smoother than the way that found it
  is wide, or matte walls would get white dots from a lamp seen in some chrome. All that a way meets later, and all that a ray for the light cache meets, sends on what it
  mirrors as if that were spread too, with its colour, as much as goes all around (`glossWhole`): it is a twentieth of the light and has no colour of its own. Without it a brown room by
  day, which has nothing but light that bounced several times, is too dark and too brown. Materials whose
  program is not known stay matte; the log names those met (`materials_taken_for_matte`). `set path_glossy off` leaves it out (`paths-glossy.txt`).
- **Light through glass** (`tint.hlsli`): for our rays panes were not there, so light came through them whole and white. A ray still goes through them, but notes that
  one was on its way, and only such a ray goes through the glass once more by itself (`panes`): each pane takes what its two faces send back at that angle, and lets
  the rest through in its colour, as dense as its picture and its corners have it. So it is for light that bounces, for mirrors, for rays to the sun and the lamps from
  wherever they start, for the light cache and for the reference; the colour of a lamp behind glass goes from `look` to `mix` in 12 bits of the lamp's own word (`packGlazed`), that of a bounced
  way beside its normal (`packGlaze`), both rounded by chance so that the mean is right. It counts for a pane that the engine's own rays keep to shade as
  glass, from its front or from both sides if it has two. The engine's programs for glass are not known here: how dense a pane is may differ from the picture, vehicles' panes
  are all taken for the same grey, and a picture that is dense all over says nothing and counts for a little colour. A way that is taken over from a pixel beside
  brings the colour that one saw. Light goes straight on: nothing is bent. The sun on the picture itself is the title's, which has a shadow map of its own for the
  colour of what lets light through (`shadow_alpha_tinted_shadows`, on for every player here); ours over it would count the glass twice.
- **The sun in windows** (`suns.hlsli`): a pane in the sun throws a patch of it onto the street, which a way finds once in a hundred thousand. But where a flat mirror sends
  it is known. Rays that meet large smooth flat things in the sun, or glass, keep them: a pane is what lies in one plane, in one box of 16 metres, of one material, with
  the bounds of the windows met on it, how much they mirror and how rough they are. Each tile of 16 pixels finds the panes that could throw the sun onto it, each pixel takes one of them
  and one spot of the sun's disc (`sunsLook`) and asks: is a window there, does it see it, does that see the sun. So a patch has the shape of the window, soft
  edges that grow with the distance, and no noise but at these. Which pane a window belongs to is a matter of the window alone, so none counts twice, and the highlight that bounced
  light finds on such a pane is left out for it. The light cache asks too, so the patches light what is around them. What is new comes in over 24 frames. Tried
  with the programs' own code on a processor against the integral over the whole wall: the same mean within 0.2 % for smooth panes, 1.2 % too dark at a roughness of 0.2. Not among them are vehicles, what is
  round or smaller than 0.15 square metres a triangle, windows farther away than the near structure goes, and lamps in windows. `set path_tinted off` leaves out this and
  the last one (`paths-glass.txt`); in the log `through_glass` is how many rays came through glass, `thrown` how many panes there are and how many pixels asked one.
- **Hints on round things**: a hint holds for a box of space, half a metre wide near the camera, and one of its six sides, and what the bound on single rays cuts comes
  back to all that share the hint. Each place had that of the side its normal is nearest to, so where a round thing turns from one side to the next its light changed from
  one pixel to the next: a straight edge down the wall of a bathtub, two shades on the foot of a washbasin. There it is now by chance the one and the other, by how
  near each is (`hintSide`), as with the boxes beside. `docs/scenes/rounds.txt` shows it.
- **Ways of the pixels beside** (`chooseWay`): of its own way and those of two pixels nearby one is taken, and it counts for less the more of the three could have
  found it. Whether they see where it ends was not asked: light that comes in by a narrow gap is seen by each of them another way, so up to half of it was lost,
  and a motel room by day had 0.92, 0.83 and 0.78 of the reference's light, its bed 0.7. `ways` asks now, by a ray from each of the pixels beside whose share is
  worth it, and what does not see the end does not count. A way of a pixel beside that is blocked here brings nothing, for the same reason.
  These rays were half of all that are sent to look, and nearly all of them say what was believed anyway. So one pixel of four asks first, others in each frame, and the rest of its
  tile only if something was in the way (`gsBlocked`). Then all of the tile have asked, so it is known in how many of four frames that comes about, and what is
  found counts by so much more: the mean is as if all asked always.
- **Lamps of which nothing was new for long** (`seenSettled`): a tile keeps how much of each lamp near it the last rays found in view, and what is seen for sure is lit by it without
  chance, so a ray to such a lamp only looks whether that still is so. Where 64 rays and more said the same, all in view or all hidden, one pixel in four that would have
  asked does, and what it finds counts four times. What comes between is met by some of the tile, and all of it asks in the next frame, as before.
  *A lamp is known again by its place and its mark* (`ready`, since version 16). Those records went by the lamp's number in the engine's list, and that list is made anew for each frame:
  one that comes on, or goes, moves others along, and what a tile knew of one was taken for another's. On a night drive a blue light had come on, and its number had been a lamp's
  that some tiles had in full view, and others behind a wall: a few squares were all blue, without a ray, and in the others one pixel in thirty asked for it and stood for the rest,
  of which Ray Reconstruction makes a round blue spot, 90 pixels across, on a road that light never reached. Now `ready` keeps the last two lists and says which of the last
  frame's lamps is which of this one's: the same mark within 6 m, or the very same place, and each has to be the likest of the other. A lamp nobody knows is asked for by all.
  And where a ray finds a lamp in view that was hidden for long (`seenShut`), it says so for the next frame and counts for itself, not for the four it was sent for.
- **When the clock jumps** (sleep, a story, a scene): a cell of the light cache lets go of a seventh of what it knows with each turn it has, some seven frames apart, and noon has two
  thousand times the light of dusk. Twelve seconds after a jump from noon to 18:20 there was more of noon in it than of the evening: white walls and a grey pool deck under
  a pink sky, and on the promenade across the river puddles that mirrored it in the sun (`drive15d`, `river-dusk-paths`). DLSS begins anew then ("The sky after the
  clock has jumped"), and with it all cells forget what they know (`JUMPED`, `cellsFind`): the ways go on to the sky for a few frames, as when the game starts. Seen on
  28 December (`p4-dusk`): three seconds after the jump a white shop front stands dark under the evening's sky, and ten seconds later it has 1.01 of the reference's light. While time runs as usual the cache is a second or two behind, which no evening is quick enough to show.
- **Where cells begin**: a cell of the light cache is 12.5 cm wide near the camera and more farther away. Its rays start 12 mm before its place, but no
  farther than half way to what is right before it: from the underside of a bin or a paper roll they began below the floor it stands on, and the floor
  mirrored a bin that glowed with the sky; rooms had pale patches along their ceilings for the same reason (`cellsAim`; `paths-foot.txt`, `paths-leaks.txt`).
- **The last millimetres below a ceiling**: rays to the sun and to lamps began 12 mm before a wall and did not count what they met in their first 4 mm, so all of a wall that is less
  than that below its ceiling was in the sun, through the ceiling. A cell of the light cache that begins at that height has nothing else in it and had the sun as a whole: a motel's bath by
  day had three to four times the light of the reference behind its curtain, and a bright line a few pixels high stood in pieces along the ceiling, above the moulding (r72, 28 December:
  `p1-bath`, `p2-room`). From a place that is moved out all counts now, from the first millimetre on, for the ways that go on as well. TO BE SEEN: `bath` and `window` in `docs/scenes/paths-ceiling.txt`.
- **Gaps in the rays' rooms** (`inGap`): a wall of the rays' scene may end below its ceiling where the picture has a moulding. What is seen in there had its rays begin in the gap,
  all of them found the sky, and a bright line a few pixels high ran along the ceiling, in the reference as well. The rays' scene has nothing right behind such a place and nothing
  for 3 m beyond, so its rays begin 12 cm before it, in the room (`paths-ceiling.txt`, `window`).
- **Slits under a ceiling** (`inSlit`): the line stayed after both (r73, `n9c`), a pixel high and in pieces, in the blue of the sky. A moulding does not quite reach its ceiling
  either, and through the hair's breadth between them the picture shows the ceiling beyond the wall, which the rays' scene has right there: its rays began where the day is.
  Whether the wall stands between such a place and the eye says one short ray, a hand's breadth lower than what is seen, for ceilings within 15 m alone; then its rays begin 3 cm
  before that wall, and it is as light as the ceiling that is seen beside it. (The lab's `slit`: from 12 cm out it was a line again, a little lighter than the ceiling.)
- **A lamp's glass** (`ownGlass`): a ray to a lamp ends before what holds the lamp (`gapOf`), so its shade and its glass hide none of its light from the room. But a shade is a sheet as
  well, whose other side has cells of its own, and those had the lamp a finger away: what came through went into the room once more. The ground below an arcade's ceiling lamps
  had 1.15 of its light, and the light cache said 1.46 of their glass where the reference found 0.48 (`paths17a`, material 198). The other side of a sheet leaves out lamps
  that are no farther from it than what holds them, in the reference too.
- **How far away what is mirrored is** goes to Ray Reconstruction, which works out from it where a reflection was in the last frame. What is smoother than 0.5 has a way for its light
  and one for its mirror, and in every other frame, when the first did not rest, the two lengths were added up: a floor beside a window, whose light came from the sky, had its
  reflections at infinity in one frame and in the room in the next, and blurred where the camera moved. Only the mirror's way counts now (`settle`).
- **What comes through a curtain** (`BEHIND_BOUND`): one way a frame looks for it behind the cloth, and what a way may bring was bounded by a hundred times the picture's own brightness. In a
  dark room with the day behind its curtain most ways that got through the window brought more than that: the curtain had 0.56 of its light, 0.25 where it is brightest, all of it as
  light as the rest, without the shadow of the window's bars that the reference shows in it (r72, `q7-window`). Now one way may bring 16 times what those of the pixels around bring.
  A lone bright dot stays under the old bound. TO BE SEEN: `window` in `docs/scenes/paths-ceiling.txt`.
- **What is round** (`rounded`, `ROUND_MOST`): what a mirror shows is shaded by the normals of its triangle's corners, and so is all that the reference's ways meet. The rays' scene has plain boxes for
  walls, houses and mouldings, with eight corners and one normal for each, 55 degrees from all three sides that meet there. The reference shaded these as if they were balls: on a street
  in the late sun it had half the sun on walls that our rule has at the same places (0.690 and 1.385, `p3-leaves`), and a fifth less of what bounces, for a way that leaves by a leaning normal may go into the
  wall. A triangle whose corners lean by more than 36 degrees is flat now. The log says how far the ends lean, before and after. TO BE MEASURED.
- **By day who asks from in there has cells of its own** (`gInner`, `innerBy`): cells in a window's frame, on a door's sill or by a crack lie half in here and half out there,
  where there is a thousand times as much light, and one answer for both is a lamp in the dark. A bath by day had 1.7 times the light of the reference, and what its
  tiles mirrored was twice too light. The first mend was not to believe a cell that is as bright as the day (`asTheDay`: more than a hundredth of the sun and 16 times
  what is usual in the picture); the way then asked the sun and the lamps itself and went on. What is darker than that and still far brighter than the room was
  believed, and behind the curtain of the bath the cells said three to five times what the reference finds. And in a room more than half of all the cells' own ways, those
  of the cells out there above all, went on at every step, 130,000 to 146,000 a frame. Now the key of a cell says whether it was asked from a place that has less than
  a fiftieth of what the sun gives (by its hint's usual light), so a frame is known twice, as it is met from in there and from out there, and each kind is believed.
  Where no hint knows that, as for the haze, the first mend holds, but for a cell that has three quarters and more of all the sun can give there (`sunnyAll`).
  A cell that lies partly in the sun is not believed from in there either (`sunnyPart`): the sill of a window has the sun on its outer edge, its cell a little of that all
  over, and the tub behind the curtain, which sees the inner edge alone, was 2.7 times as light as the reference has it.
  At night there is one kind.
- **Whose place a cell is lit at** (`lightOn`): a cell gets its light at one place in each frame, that of a ray which asked for it, and says the mean of them. On a ledge, a
  frame or a balcony half of them lie in the sun, so it matters whose they are. The first ray to ask in a frame chose, and those were always the rays of other cells, for
  they come first in the row; they see far more of what lies in the sun than the picture's do. In a street at five in the afternoon the cells said 1.3 to 2.4 times what the
  reference finds where the picture's rays end. With one chance in four for each of the picture's rays, and the other cells' only where none of them had asked in the last
  frame, it still was 1.2 to 2.1 times: a frame has about two such rays for each cell that is asked for, so many cells meet one only now and then, and the others chose in
  between. (A bath had light straight from the sun on its walls, which the reference finds nowhere there.) Now a place of the picture's rays stays until they have another,
  for 32 frames at least, and the rays of other cells, of ways that have bounced and of the haze choose only where there is none; the place has with it whose it is and
  since when. What the picture's rays have not asked for lately is lit half as often (`cellsFind`): nothing in the picture has its light from there directly.
  And so is, from 28 December on, a cell that remembers all it can, which is one whose light did not change of late: it is as sure as before and only later to follow, by some
  six frames until it notices. Cells have a sixth of all rays and a third of the ways that go on, about 0.8 ms by day and 1 ms at night together. TO BE MEASURED.
- **What a mirror may show**: the bound on what one ray may bring, a few times what usually comes to a place, is for the light on it, and what it cuts is given back as
  a mean over the place. Mirrors had the bound and got nothing back: by day the window of a room stood in no dull wall, ceiling or bed cover, and they were a fifth to a
  half too dark and too red, for what they mirror is blue there and what they spread has their own colour. Now a mirror's way may bring eight times what is known to
  come from where it goes (`hintFrom`, the hint's own table), and where one way does for light and mirror both get back what was cut. What comes through curtains and
  leaves from behind is not held to what usually comes from before any more either.
- **The four ways that most comes from are known more finely** (`fineOf`, `hintPlace`, `hints`): a hint's table has 64 ways, each 25 degrees wide, and a window at the
  other end of a room is 5 to 10. Of ten rays sent its way seven met the wall beside it, the others brought more than the bound lets through, and what is cut is spread
  over the place. Each hint has 4 x 4 parts of four of its ways besides, 1 KB in all; which four, that is looked at each frame. Tried with the same sums on a
  processor (windows of 0.4 to 1 m, 2 to 6 m away, the room 500 times as dark): 1 to 3 % of the light is cut and was 11 to 27 %, and one ray is worth three.
- **What the bound cuts comes back by the way it came** (`teachCut`, `cutFalls`, `mix`): in a room by day most of a window's light is found by few rays that are each
  worth too much, so a good part of it is cut and given to all pixels of the place, half a metre wide. It went to all of them alike: the folds of a bed cover and the
  sides of a lamp had neither the light nor the dark side they have in the reference. The place keeps by which way the light came now, and each pixel gets it by
  how much it faces there, with the highlight of it where one way does for light and mirror. The bound is the same for all of them, so those that hardly face the
  window lost nothing and those that face it most lost most: the place keeps how much one has to face there at least, too, from how much was left of each way that
  was cut. And all pixels of a place together get back what they lost. (The best fit to each, as it was first, gave a tenth to a third more than that where
  windows are at the side: a bath by day was 14 % too light.) Tried with the same sums on a processor (one window or two, faces up to 42 degrees apart, three
  bounds): those that face it most have 0.9 to 1.0 of their light and had 0.6 to 0.9, those half way 0.94 to 1.08 and had up to twice as much.
  A place is half a metre wide, though, and half of it may lie in the shade: the back wall, the tub's side and the floor of that bath got 1.3 to 2.2 times their light, the darker
  the more, and all of it was light the bright tiles beside them had lost. So a place keeps how bright what is left of the ways is on the mean, too, and what was cut goes
  back to each pixel in proportion to what is left of its own light. Only where more is cut than left, so where hardly any way finds the light, the rest goes to all
  by the way it came, as above. (`even`, which has the pixels of a tile give together what the last frames found there, goes by what the rays found, so by the light without
  what was given back, and what came back grows and shrinks with that. Once it counted that in on one side alone, and took it away again: rooms by day had 0.7 to 0.85 of their
  light.)
  **Rare light is believed.** What one ray may tell of what was cut from it was bounded too, at 2000 times how bright the picture is, and a small lamp far down a road is worth 15000
  times that to the one ray in some thousand that finds it: the walls of a made-up avenue with a hundred such lamps had 0.81 and 0.88 of their light, all of it 0.90. The bound is 40000
  now, and the sums are in coarser parts, up or down by chance. A place sees such a ray every thirtieth frame, and that made another thing show: where the last ten frames strayed far
  from the long mean they were believed, so the mean jumped up with the ray and was gone ten frames later. One frame counts for no more than eight times the mean there now, and the last
  frames have to be twenty times darker before it falls with them (2.5 times brighter, as before, for it to rise; lamps that go on or off are known by themselves, `changed`). In
  the lab beside the exact light: the avenue 0.90 before, 1.01 now (its walls 0.98 and 0.99), a wet street under neon 0.92 and 0.96, a bath by day 1.07 and 1.07,
  a night street 1.02 and 1.02; from frame to frame the light of one pixel strays 0.83 and 1.15 of itself on the avenue and 0.82 and 0.89 under neon (1.24 and 0.93 with the old memory),
  before Ray Reconstruction. TO BE SEEN on the card: `p34`, `path_order 8192` of the measuring programs `switch18`.
- **What bounced rays meet has its own colour** (`meet`): a ray for the light is as wide as 0.15 of its way, and the picture of what it met was read as coarsely as that, 30 cm at two
  metres, four levels coarser than the reference. The pictures of many things are laid side by side in one, and that far down they run into each other. 0.02 of the way now. Rooms on
  the card were short of red, 0.74 to 0.79 of it in a tub where blue was right, and the lab, whose things have no pictures, had nothing short, with a curtain or without. TO BE SEEN
  on the card: `p34`, `path_order 512` of the measuring programs `switch18`.
- **What a scene can leave out**, to compare (`PARTS` of `paths.rs`; `usual` puts it back, and so does the end of the scene): `path_signs`, `path_glossy`, `path_through`,
  `path_alike`, `path_cover`, `path_haze`, `path_fine`, `path_glitter`, `path_glints`, `path_tinted` and `path_wet` on or off, `path_shade` and `path_narrow` from 0 to 1 in sixteenths, `path_layers` on to see which
  layer is in which mirror.
  `path_order` takes a number, the sum of some `ORDER_`s there: other programs run beside each other then, or do a thing another way (`TRIES` of `trace.hlsl`), and the light is the same with all but 8192. The marks of the
  card's clock say in one start which of them is the fastest.
  Bounced light in the shade outdoors was cut by a quarter once and the title's measure of narrow places counted for 0.55 of its strength: `path_shade` is 1 now and
  `path_narrow` 0.25, for the rays find most of what is narrow themselves; on people it takes none off (`skin`). `docs/scenes/light14.txt` shows all of it in some eleven minutes.
  `docs/scenes/paths-costs.txt` leaves out one after the other and has the card's clock say what each costs, by day and on a rainy night.
  What is rough mirrors by as much less as it has less light; the engine's own rule for mirrors in narrow places is not used, for by it a wet door frame
  was near black beside a handrail.
- **What it needs**: an NVIDIA RTX card, DLSS and Ray Reconstruction, which it turns on. What the denoiser is told of comes from the paths: how far
  mirrored things are, the surfaces' relief, how quickly the light changes (`rr_decode.hlsl` with `PATHS`). While something is missing the engine's own
  light stays and the menu says why (`hindered`).
- **What it takes**: a buffer of 646 MiB (1364 for the larger size), only while it is on. Its programs are compiled before play (`ours.rs`), and then
  there two seconds after it is turned on. Without that step (`LARP_PC_RENDER_PREPARE=0`) a driver that has never seen them needs a minute; the game goes on with its
  own light meanwhile. The line `path tracing:` of the log says how many rays there were and what they met.

**Which of two layers mirrors what** (`path_wet` in a scene, `paths-wet.txt`). The title has two pictures of mirrored light for its last shading. The first has the
normal and the roughness of one layer of a pixel, the second is for the other layer, where there is one. Which layer is which its pass over the materials says
(`CS_GenerateMaterialMasks`, `f0c91b4d2578f5bf`: 8 in its flags for two layers, 16 and 32 for the first of them), and that is not always "what is on top, then what lies
below". Water on vehicles is beside the thing and not over it, and where water lies on a varnish the paint below has no mirror at all:

| Surface | First mirror (`OFF_GLOW`) | Second mirror (`OFF_THRU`) | What ours had there before |
| --- | --- | --- | --- |
| dry varnish and car paint (kinds 1, 13 to 17) | the varnish: its normal, its roughness, 0.04 or 0.08 at a right angle | the paint | the same |
| wet ground, puddles, walls, clothes on the ground | the water: 0.02, the drops' and ripples' normal, the roughness below it less the square of how wet it is | the thing itself | the same |
| wet varnished thing, no vehicle | the water | the varnish | the second was that of the thing below the varnish |
| wet car paint | the water | the varnish | the second was that of the paint |
| wet chrome, rubber, glass and plastic of vehicles | the thing itself | the water | the thing itself twice, no water |
| dry satin and velvet (7, 18 to 20) | the sheen: the thing's normal, a roughness of its own | the thing itself | the same |
| wet velvet, no vehicle | the water | the thing itself | the water had the light of a sheen, and no ray |
| people's wet skin, wet clothes | the water: its normal as far as it is wet | the skin | the first was that of the skin, as rough as that is |
| eyes, always | their film: no roughness, the eye's own ripples | the eye | the first was that of the eye |
| all else | the thing itself | none | the same |

Where there is little of a layer the title casts dice for each pixel and frame, whether it is there: a varnish that covers less than a half, water of less than a fifth.
`secondLayer` (`matter.hlsl`) does the same sum with the same dice and notes for each pixel the second layer, if it is not the thing itself: its normal, how rough it
is and which it is, in the four bytes that only people's hair had (`OFF_DYE`). `paint` (`gather.hlsl`) holds that against what the title says of the first. Tried
with the title's own lines on a processor: of 262144 made-up surfaces of twelve kinds every one had the same two layers, the normal to 0.1 degrees and the
roughness to 0.015. `place` (`path.hlsl`) then has the thing itself (`s`), what is on it (`c`) and what mirrors beside that (`m`: the thing itself, or the
varnish under water), each with a ray of its own, and `together` puts them where the title has them. Which way light comes in from around, and all that is kept of it from
frame to frame, goes by the thing itself alone, however the dice fall; what is mirrored is kept from no frame to the next, and the reference adds up only frames
with the same two layers.

The lamps' highlights go by the normal of the layer they stand in (`weigh`, `lampGives`), and a drop has its light although the paint under it is turned away from the
lamp: that was lost, and it was too weak where the paint faces the lamp by less than three degrees. Ray Reconstruction is told of the layer that mirrors the most and of how far away what that one
mirrors is: of the water or the varnish on top, on chrome of the chrome itself (`as_traced`, `rr_decode.hlsl`).

What one layer takes from the other is the title's: it lowers what a thing mirrors by what lies on it, for between water or varnish and metal there is less of a
step than between air and metal, and it weighs its two pictures by the layers' share. Ours holds light alone, as bright as it comes in, and takes nothing off for the way
through the upper layer, or it would be taken twice. The programs that do that shading for varnished and wet things are not among those in the repository, so this is known
for the first picture only, where it was measured ("Water and varnish on a surface"). That the second has the weight of the second layer follows from the flags and not
from a measurement. `set path_layers on` is for that measurement: it paints the first picture red and the second green and leaves out all other light of ours.

**The reference** (`shaders/paths/truth.hlsl`) is what the light is measured against: the same picture worked out without any short way, frame after frame,
while the camera and the world stand still. `set path_reference on` in a scene asks for it (`off`, and the end of the scene, end it); no setting does, and a
player never meets it. The scene goes on once it has a frame (a new driver or build takes up to a minute to make its program), and says of each shot how many it has. It runs behind all of the normal way and writes over what that found. `docs/scenes/paths-truth.txt` takes five places both ways, and
`python native/tools/truth.py --folder FOLDER` says how far each picture is from its reference, in which tiles most, and paints it.

- **What it leaves out** is what makes the normal way fast and can make it wrong: the light cache, the hints, what is taken over from other frames and pixels,
  the bounds on what one ray may bring, all evening out, the title's measure of narrow places (`path_shade`, `path_narrow`), and smooth mirrors taken for
  flawless.
- **What it asks**: in each frame, whatever the profile, one way all around, one that mirrors, one more off a varnish or water, one through what is thin;
  two lamps in front and two behind. A way goes on for up to 12 places, from the third on chance ends some and the others count for as much more. At each
  place it asks for the disc of the sun and for one lamp of all there are, and takes along what glows there. The sun and the lamps are only asked for and
  never found by chance, the sky and what glows only found by chance: no light counts twice and none is missing. The sun that windows throw about is asked for too, by
  all panes that are known. The first steps of a pixel's ways go through
  one even sequence in time; everything else is new chance in each frame, for sequences as in the normal way (`rnd2`) keep to one another over a thousand
  frames, and a mean of so many settles beside the truth.
- **What it adds up** are running means of 56 bytes for each pixel, in a buffer of their own (117 MB, 279 for the larger size). That and the program are made
  when a scene first asks; until then there is no memory, no program and no work for it. The memory stays until path tracing is switched off.
- **When it begins anew**: if a frame was left out, the picture's size changed, or the camera or the sun is not where it was in the *first* of the frames
  added up (2 mm, what the trembling for DLSS does to the view, 2 % of the sun's light). Nothing else is watched: what moves in the picture, lamps that go on
  and off or clouds are averaged, so a scene has to `freeze` first. `set path_reference off` and `on` begins anew too. Since the picture trembles, a pixel at
  an edge shows two surfaces in turn: each pixel adds up the one it had first, and shows a neighbour's mean while it has the other.
- **How ours compares**: with each such line goes another, for 8 x 6 parts of the picture: how much of the reference's light ours has there, and what it
  mirrors, both before the exposure's curve. That is the number to go by. In a picture the curve and the 8 bits take light from a reference that is still
  grainy: a bath tub looked twice too light beside one of 361 frames. A second line says in the same parts what the bound on one ray leaves of all that
  mirrors' rays bring (little: they meet bright things by chance only, and no spot is known there), and how much of what ours mirror is lamps' highlights.
  Four more take the light that bounces step by step, each beside the reference's: what the rays find and what of it is the sky; what the bound leaves, and what is
  there once the ways were shared; what is given back, and what the measure of narrow places leaves; the lamps, and what the light cache says of the places that the
  reference's own first ways meet beside what it finds there itself. The first step that is off is the one to look at.
  Two more follow: how much of what the reference mirrors is there once neighbours have shared their ways, and, for each material that the reference's first ways meet, what the
  light cache says is sent on there of what comes straight and of what comes from around, beside what the reference finds of both (`said`).
- **How far it is**: the line `path tracing: the reference` of the log, every 120 frames, has `frames`, `ways` (of each kind, for each pixel), `rays`, and
  `off_by`: how far chance may still put the light of the mean pixel off, as a part of it. A frame has some 36 rays for a pixel and is reckoned at 60 to 150
  ms on an RTX 4080 at 1280x720 (not measured yet), a minute at some 600 frames. It grows with the pixels.

What it shares with the normal way it can't show a fault of. That is:

- **The rays' scene**: simpler than the picture, and simpler still far away; no grass (but what `among` makes of it, by the reference's own light), no hair,
  little of what is small. Rays start a little before the picture's surface (`startOf`), at later places 12 mm before it or half way to what is nearer. Ways
  that a normal map leans under the surface itself bring nothing.
- **What a surface is behind the first place**: its colour as `albedo` has it, its metal and gloss as `finished` has them, at every place of a way and as smooth as
  they are; what is painted by the numbers of `varnish`, no smoother than a roughness of 0.14. What neither knows is matte. Leaves and curtains let light through by the rule of `meet`, and nothing else but glass. Panes with a
  room behind them are solid from outside and not there from inside.
- **Glass on the way of light**: what it leaves (`panes`), and which panes throw the sun and how much (`suns.hlsli`).
- **The lamps**: the title's formulas for their middle (`lampLight`, `shine`, `inside`), what share of them bounces (`share`), and that nothing within 35 cm
  of a lamp is in its way, or as far as the title has it for that lamp where that is more (`gapOf`: the half float at 104 of its record, where its own rays end).
  A lit advertisement shines by a lamp that stands some 70 cm behind its whole panel and has no shadow in the engine: such a one gives its light from the pane on. What
  glows itself and turns its back to the lamp, where at least a third of its light goes, is looked for once a frame (`lent`, twelve ways a lamp, all beside each other); all before it, along the lamp's axis, lets
  its light through, and nothing else does. The log says it with what light meets (`gap`). Shadows are those of `clearToLamp` and `seesLamp`.
- **The sky and the air**: the title's two pictures of the sky, less light below the horizon, clouds before the sun as `cloudAt` has them, and air only on the
  first stretch of what is mirrored (`hazed`).
- **What mirrors take from the last picture** (`shownThen`; for the light only what lies within a few centimetres, the other side of a corner or a fold), which has the reference's own light in it by then. `set mirrors_ask_picture off` leaves it out of
  both.
- **What touches people**: on skin and clothes where ways of light start (`closeStart`), and what the picture's depth shows within 5 cm of them, with the last picture's light
  (`intoThem`, `fromThem`). So 1 of the reference says nothing about these; the made-up head of the lab does, whose light is worked out with every strand of hair.
- **How light, mirror and layers are put together**: the title's shading, with the share of light its table gives a mirror (`whole`, within 0.03 of it), which layer
  each of its two mirrors is of (`secondLayer`), light through thin things by its thickness, and the ground under low plants. The sun on the pixel itself and its gleam there are the title's.
- **Glass, water and haze** before the picture stay the normal way's light altogether. So plants, hair, windows, water and fog are not what to judge by it.
- **Light through people** is not in it at all (`flesh`): where ears and hair stand before a light the normal way is lighter, and right to be.
- **What comes behind it**: Ray Reconstruction still runs over the picture, and the window has the title's exposure and tone curve in it. `truth.py` undoes
  sRGB alone, so in bright parts a stop looks like less than one.

**Its one buffer** is bound by its address alone, so the card holds no program to its end. A place in the row of rays that nobody had written was taken for a ray,
which can lead 100 MB past the end: most likely that is how the card was lost at `high`. `shaders/paths/bounds.hlsli` stands before every access now: what lies past the end is the end.

## Copies

`transfer.rs`: clears with the values the engine keeps for them, copies between textures, buffers and rows of texels in memory, and queries with
heaps of ours whose answers go where the engine reads them.

## Submission

`objects.rs` (what the engine takes for the console's queues, lists and fences) and `submit.rs` (what goes to the card).

The engine's lists are the order. A list of the engine's is an object of ours with a row of orders in it: run this list of ours, wait until a word is at
least so much, write a word, tell when the card is here. Our recorder's lists are filed there as they end; the waits and writes come from the
engine's own code, which calls the list's methods for them. When the engine gives a list to its queue the row is taken out at once: it uses the list
again right after the call.

The queues: one for graphics and four for computing, each a queue of the card's, and two for the end of a frame ("Present"). `Submission::go` works the rows off: what follows one another without a
wait goes to the card in one call (110 calls a frame before, about 5 now).

* **Words.** The engine's waits compare for "at least", and its values only rise; each word is a place in the title's memory. A write behind work of ours
  becomes a signal of the queue's fence, and a wait for that word a wait for the signal, on the card. A wait for a word the processor writes
  (one a frame) holds that queue's row back until the word is there.
* **Whoever sleeps on a word has to be woken.** On the console the engine's threads watch the memory of a word; here they sleep on it (`Word::wait`, in
  place of the engine's `+0x4FB0A90`), so `Word::reached` stores and wakes. Without the call they woke by their time-out: 40 frames a second
  instead of 47. The log says how many waits ended which way; "not woken" has to stay at nought.
* **Allocators.** The engine has an object "memory for lists" for each page of its arena (216 for each kind) and nobody there checks for an empty
  pool. Two noted on one page are one too many when many threads record, so `tokens.rs` gives the older one back. Ours are only there to be asked for: the
  allocators of our lists are the recorders'.

What this brought: the frames of a still camera follow each other within 0.1 ms (2.3 to 2.8 ms before), and computing beside the graphics works
(50 frames a second at the beach against 47 without, with five recording threads instead of eight).

Computing beside the graphics needs a second context for the thread that records it, and the engine has places for twelve in all. With its own five recording
threads that fits. In five frozen views of the city at 4K it took 0.9 to 1.4 ms off a frame (24.6 to 28.1 ms). On a drive at 1440p it brought 54.9 frames a
second instead of 53.1, but the slowest came later (99 of 100 within 26.4 ms instead of 24.7): five threads are done with recording after 15 ms, eight after
10. So eight threads can share the three contexts there is room for (`engine/beside_shared.rs`), and do; the log says which jobs have
one, whether they asked for it and used it, and how long jobs waited for one. A job without one still has its turn on the engine's compute queue, which takes
the lists strictly by the jobs' numbers, and has to hand it on; that was missing at first, and the engine stood still a few frames into the world.

By turns in one start at a noon street (`docs/scenes/ways.txt`), a frame took 20.6 ms in place of 21.3 in 2560x1440 with DLSS at Quality, 36.5 in place of 38.1
drawn at full size, and 34.3 in place of 35.8 with path tracing; over all of it, 99 of 100 came within 41.9 ms in place of 44.2.

## Present

`present.rs` knows when a frame ends, `screen.rs` shows it. When the engine calls its queue's present, on the thread that feeds the queues, one small list
draws a triangle into the next buffer of the window: the engine's picture, its interface over it, the panels, and for a test scene a copy to read back.
Then the window's present (`screen.rs`; the window itself is `system/window.rs`). The picture's
buffers are ours, three of them. HDR is the player's setting and changes the buffers' format and the last step of the shader (`shaders/screen.hlsl`).

**The end of a frame beside the next one** (`overlap.rs`, from Tequila; the queues in `submit.rs`). It is there when asked for: `LARP_PC_RENDER_OVERLAP=1`. Ray
Reconstruction takes 5.4 ms of a frame at 4K on an RTX 5080 for laptops (2.7 ms at 1440p) and only computes, and what the engine does behind it (exposure, bloom, the interface) comes on top.
The engine has sent the next frame's lists by then, but on one queue they wait. So Ray Reconstruction runs on a queue for computing, and what follows it up to the present on
a second one for graphics, the window's; the engine's own queue goes on with the next frame at once, which begins with culling and geometry. No picture is held back: each frame's
end still comes behind all of its beginning, in the same order. The two share the card, so a picture can take longer from its first list to the window than without: look at the delay
as well as at the frames in a second.

* **Two lists for one evaluation.** Ray Reconstruction's inputs are clean colours and movements that are made from the engine's (`dlss::decodes`). That goes on the engine's queue, at
  the end of a list that also makes the copies; the evaluation alone (`dlss::evaluates`) is a list for the queue beside (`Recorder::alone`). An evaluation that creates, starts anew, or is
  one of the first eight in a row stays whole, in one list on the engine's queue (`dlss::goes_on`), and so does Super Resolution without Ray Reconstruction.
* **Who waits for whom.** Every list says what it reads and writes (`Touch`): textures, bytes in the title's memory, structures for rays. A list of the next frame
  that writes what the end still reads, or reads what it writes, waits for the end, and with it all that follow on that queue. A list that does not say
  (a table of views whose length the engine does not give, work of our own) waits too, so what is not known costs time and is never wrong. All else is known: a program
  finds its views in the tables it is given (those written by hand name none and are taken to read all of them, and to write to those that can be written, but for the few that the pack says write nowhere: bit 3 of the flags), and the pack takes none that reads the title's memory by address.
* **Copies.** Where one texture stands in the way, the end reads a copy made at the end of the frame's geometry (`Twin`): the depth buffer, two small volumes, and so on. They are found
  while playing: the first frame waits, the next one has the copy. At most 16 of them and 128 MiB. A program that is given a view's number in a table is given the copy's. The picture of
  one texel with the exposure goes the other way: the next frame reads what it was a frame before.
* **The light's measure.** Sixteen bytes that say how bright the picture is to be. The engine has two places for them and writes them in turn at the end of a
  frame. The next frame's draws read the new one, its lights and all behind them the older one. The end writes the new one into memory of ours, and it is
  brought to its place just before the next end begins: until then the draws find there what it had two frames before. So their measure is one frame older
  than that of the lights, where it was one frame newer. It moves slowly, and where the picture changes at once there is no end beside the next frame.
* **Copies for the title's processor.** The last thing in a frame are copies of textures and buffers to where the processor reads them. A list that does nothing
  else, of things the end was not at, runs in front of the end, on the engine's queue: the next frame may write them early on.
  The card's clock, which the title asks behind the last draws of every frame, is read in a list of its own and runs in front of the end as well.
* **Words.** A word the end writes is said by the end's queue; if the next frame says it again, by the same queue, behind both.
* **The next frame but one.** The engine's thread for the frames waits until the card is done with the one before the last (`+0x2474740`), and then has little more than
  half a frame's time to get the first lists out. If it waited for the end too, they would come too late and the card would run dry. So it goes
  on when all but the end is through (`Word::wait_soon`), if the end is no concern of the frame that begins (`End::is_apart`). What the engine writes anew
  for each frame it has three times, or keeps by the card's own word, but for one frame heap (18 MiB) that had two turns. It gets a third where
  the engine reads how many there are (`engine::three_turns`). An end that is at one of the other two heaps with fewer, or that
  hands the processor an answer (the card's clock, a copy), is waited for as before, and so is a frame without an end. `LARP_PC_RENDER_RUNS_ON=0`: always.
* **When not.** With generated pictures, which are made of what the engine's queue has at the present; while the renderer takes pictures of its lists; when the window changes; in the
  first eight pictures of Ray Reconstruction. Then the engine's queue waits for the end and goes on as before.

What it brings (RTX 5080 for laptops, the same street by day in turns of one run, `usual` against `old=end`): at 4K 26.9 ms a frame instead of 28.7 and as even, but the card is
through with a frame 78 ms after its tick began instead of 64. At 1440p, where the processor has its share in the time, 21.2 ms instead of 20.5, and 55 instead of 51 after the tick.
The delay comes with it: a frame's beginning shares the card with the end of the one before, and its end with the beginning of the next, so both take longer, and only what the card
does better with two things at once comes off the time for a frame. A queue for Ray Reconstruction that goes first ends no sooner. So it stays something to ask for, and there is no rule
that turns it on where the card is the slowest: that is where the delay is longest. Nor would a copy help where the next frame reads what the end writes (two thirds of the
ends at 4K, one texture): it would be the picture of one frame before.

The log says how many ends ran beside the next frame, how often a list had to wait and for what. `LARP_PC_RENDER_OVERLAP=says`: the log has every reason to wait there is, with the
list it is in; a folder's path: the same, and a file for each hundredth such frame with what its lists touch. `old=end` in `LARP_PC_TURNS` puts Ray Reconstruction back on
the engine's queue for as long as the turn lasts; the window keeps the queue it has.

### Sharpening

What DLSS makes is sharpened before the engine goes on with it (`sharpen.rs`; the player's `upscaler_sharpening`, 0.2 where nothing is said, and
`upscaler_sharpener`: AMD's RCAS, or its CAS). DLSS writes a texture of ours then, and the filter (`shaders/sharpen.hlsl`) writes from there into the
engine's, so no picture is copied. The engine's picture is linear light at that point: the filter works on a scale that is even to the eye, and holds what
comes out to a little over the brightest of its neighbours. The programs are compiled on a thread when they are first wanted; until then, and where they
cannot be made, DLSS writes where the engine wants it.

### Panels

`src/panels/`: how the game runs, in a corner of the picture (F9: how fast, all of it, off), the player's settings (F10), and for some seconds each
trophy that is got (PC_SYSTEM.md, "Trophies"). Nothing of a panel is
drawn by the card but the panel itself: a thread of ours works out what it says (`page.rs`), Windows' own drawing makes a picture of it in ordinary
memory (`paint.rs`), and the present lays that over the frame, texel for texel, from memory the card reads directly. A panel is painted anew when
something on it changes, the figures four times a second. While none is open, that is a look at one number a frame, and the thread sleeps.

The keys come from the window (`panels::message`, before the input side sees them), pads are read by the thread while the menu is open, and the game
hears of neither then.

Pixels are drawn four at a time, and at a panel's edge some of the four lie outside of it. Nobody sees what comes of those, but they read too, and
memory given by its address alone has no length the card could hold them to: the first version lost the device. The shader keeps them inside.

## Long frames

`render/slow.rs`. A player feels the few long frames. Whatever of ours can hold one up adds how long it did to a sum of its kind: a draw that waits for its
graphics program or for a texture, a texture that is made, memory that is mapped or comes from Windows, lists and pictures handed over, a thread that
sleeps until the card is so far. When the window shows a frame that took half as long again as they did before (and 6 ms more), the sums' growth since the
last frame is kept; with the rate, every five seconds, the log has the four longest: their number, how long they took, when they were over, and what there
was of each kind. All threads count together, so it can be more than the frame took. What is usual is the middle one of the last ninety.

If next to nothing is there, the engine itself was slow. `LARP_PC_RENDER_LOOKS=1` shows with what (`render/looks.rs`): a thread waits for the next picture,
and when that is late it looks at the stacks of all threads, every eight milliseconds until the picture is there. Each is stopped for some microseconds
then; in usual frames nobody is, but for one look every three seconds to compare with. The log has the stacks by numbers.

With the same switch the calls into the driver are timed (`slow::begins`): one that takes a millisecond or more has a line of its own, with the programs,
how long ago their state was made and how often a list had it set. (The first dispatch or draw with a program costs no more than the others, a microsecond,
measured with 300 of the game's programs that came from disk. What takes long now and then is the driver putting another version of a program in place, one it
compiled behind our back while the game ran.)

Nothing slow happens under a lock that every draw needs: textures of the engine's are made outside the book's lock and only entered under it (two threads
may make the same one at once; the first in stays), and each of the engine's shared tables has a lock of its own while it is written (`engine/tables.rs`).

## Looking at it

* Every `LARP_PC_RENDER_EVERY` frames (300) each part writes a line of counts, one after each of the next 26 frames, so that no frame waits for all of them.
  What was refused, and why, is in the first and the last line.
* `LARP_PC_RENDER_TIMES=1`: the card's own time for each program, target and kind of work (`clock.rs`); `=2` names more.
* `shot` also writes `<shot>-list.txt`: each draw and dispatch with its programs and what was bound, the order the lists ran in (`RAN`) and what was
  left out (`LEFT OUT`). `t2.5=` is entry 5 of the table in slot 2; `n2.5=` one a program takes by its number alone; `w6=` the engine's word 6 of a dispatch.
* `LARP_PC_RENDER_LOOK=<hash>+<hash>` with a `shot`: `<shot>-look.txt` says from where in the engine such a program was called (`called from`), and has
  the buffers it read, word by word; `<shot>-tex<n>.bin` is each
  of our textures it named, whole: `HTEX`, then width, height, depth, format, bytes of a row and rows as words, then the rows.
  Its buffers are there as they were right behind the call, in `<shot>-<program>-<entry>.buf`.
  The word `rays` among the hashes keeps all that rays can hit: each list of instances (`-top-<address>.bin`, 64 bytes an instance), every
  structure's line (`-structures.txt`; behind them a line for each with triangles that are not solid: whether it has micromaps or why not, and what its
  materials say), what became of each since the start (`-past.txt`), which way every triangle faces (`-corners.bin`) and
  where each structure's are (`-places.bin`).
* `LARP_D3D12_DRED=1`: when the card is lost, the host's failure line says which command of which of our lists it was at, by name (`crash.rs`:
  a marker in front of every draw, dispatch and build), and the address it could not read, if it kept one, with what lies there and what went
  lately. (Windows' system log has the driver's own record beside it, source `nvlddmkm`: the same `ESR` address in two losses is the same
  instruction.) With it the lists of instances are also gone through on the processor, slowly, and the first bad instance of each kind is
  written down.
* `LARP_PC_RENDER_CHECK=1`: whether the card has what the game has (`whole.rs`). What the game loads reaches the card as copies, and one that went wrong and is never
  made again leaves a thing out of the picture for as long as the game has it, while nothing fails and nothing is logged. So all that lasts comes back from the
  card, 32 MiB every nine frames, through the windows that programs read it through, and is compared with the game's memory: the buffers, constants at their short
  addresses too, texels of 12 bytes through their windows, and the frames' data the processor reads too; and each persistent view is compared with
  its record. The log has a line that begins with `check:` for each round of the bytes and of the views, and a warning for whatever was not the same three
  times in a row: which bytes, of which object, and both sides of the first of them. What the card writes itself, by programs or copies, is left out.
* The scene runner's `shot` also asks for a contact sheet, once its picture is written (`sheet.rs`; it holds the game up for a second or two, and after
  more than a second DLSS begins anew: a picture of the first frames after that has every second column without samples of its own): `<shot>-targets1.bmp` and on, every texture we draw into in a tile of 320 x
  180 with its number, and `<shot>-targets.txt` with size, format, least, greatest and mean value and texels that are no numbers. The first
  tile that is wrong names the pass to look at. A shot's files come to some 90 MB, 75 of them the pictures of the targets. `LARP_SCENE_SHEETS=lists` leaves those
  out, `none` the whole sheet, and then the game is not held up either. Whoever tests all day and looks at the shots alone should say so, for the disk's sake.

* Scenes (`docs/scenes/test-spot.txt`): `camera X Y Z PITCH HEADING` takes the picture from a camera of the scene's own, so that two builds or
  this renderer and the old path can be compared texel by texel; `ready S` waits until every pipeline asked for is made. The title's idle camera is
  sent away while a scene runs, and time is not stopped while the title saves.
* **Pads, keys and mouse always reach the title, in a test too.** Whoever sits there can take over: from the first touch to ten seconds after the
  last the scene lets go of its camera, of time and of the player, and the title does not end before a minute without a touch. The log has `the
  player takes the controls` and `has left the controls`; what is measured or pictured in between is not compared.
  Ten seconds after the last touch the scene goes back to its place, its time of day and the title's camera (`scene: back to`), and goes on from there;
  a wait begins again.

## Switches

| switch | |
|---|---|
| `LARP_PC_RENDER_PACK=<file>` | the finished programs, with the list of the engine's pipelines beside them (`.pipelines`); without it `render.pack` beside the program |
| `LARP_PC_RENDER_COMPILE=<threads>` | compiles every pipeline that is not kept yet, and ends; the title does not run |
| `LARP_PC_RENDER_PREPARE=0` | the start does not look whether pipelines are missing, and compiles none before play |
| `LARP_PC_RENDER_KEEP=0` | compiled pipelines are neither kept nor used from disk |
| `LARP_PC_RENDER_BESIDE=0` | a draw that misses a pipeline has only that one made, not those it was drawn with side by side in earlier runs |
| `LARP_PC_RENDER_PIPELINES=<n>` | so many pipeline states stay at the most, whatever memory the PC has (few of them: a test of taking away and making again) |
| `LARP_PC_RENDER_LEARN=0` | tells the driver every second that what it learnt about the programs is of no use any more, so that it compiles none again beside the game (`driver.rs`) |
| `LARP_PC_SCALE=<0.2 to 1>` | how much of the output's width and height the title draws itself under its own upscaler (`scale.rs`); unset is 1, every pixel (the title's own number is two thirds) |
| `LARP_VSYNC=1` | every present waits for the screen's refresh |
| `LARP_REFLEX_PACE=driver`, `=none` | with Reflex on: the driver's sleep before a game tick, or none, in the place of our own wait ("Reflex") |
| `LARP_REFLEX_LEAD=0` | our wait goes by the engine's threads alone, not by the card |
| `LARP_REFLEX_STANDS_US=<n>` | how long the card, or the render thread, may stand in a frame for the input to be younger (400) |
| `LARP_REFLEX_TRACE=1` | every frame's numbers in the log, and the card is looked at whoever paces |
| `LARP_NO_TEARING=1` | presents are left to the desktop, which shows them with the refresh |
| `LARP_PERF_OVERLAY=simple`, `=full` | the figures (F9) are there from the start |
| `LARP_ANISO=<0 to 16>`, `LARP_ANISO_ALL=1` | samples for surfaces seen at a slant (16); also for samplers that only mix two levels |
| `LARP_MIP_BIAS=auto-soft`, `=<levels>` | textures one level softer than the engine asks for while the picture is enlarged; so many levels more or less. Without it they are as sharp as the engine asks for, which is what DLSS wants |
| `LARP_SECONDARY_MIP_BIAS=0` | what the engine asks for while the picture is enlarged is not looked at (textures a level or two too soft) |
| `LARP_PC_RENDER_WAIT=0` | a draw whose pipeline is not made yet is left out instead of waiting up to 5 s |
| `LARP_PC_TEX_THREADS_FIRST=0` | the two threads that bring textures to the card have the engine's workers' importance, not one more |
| `LARP_RAW_SHADOWS=0`, `=sun` | the shadows stay as the title smooths them while Ray Reconstruction makes the picture; only the sun's do not |
| `LARP_STEADY_LIGHT=0` | the light from all around loses its history beside things, as the title has it, also while Ray Reconstruction makes the picture |
| `LARP_RAIN_VECTORS=1`, `=0` | drops of rain leave their motion and depth for DLSS, as the title has it, or neither of them |
| `LARP_RR_HAZE=0` | the guides of Ray Reconstruction say nothing of the haze in front of a surface |
| `LARP_LAMP_SHADOWS=0`, `=cars` | lamps shine through walls where the engine lets them; cars' lamps throw shadows too |
| `LARP_LAMP_HOUSING=0`, `=any`, `=near`, `=wide` | a lamp's own fixture throws shadows wherever the map does not say otherwise; for no lamp; only what is within 35 cm of one does not; both |
| `LARP_LAMP_RAYS=0` | rays of lamps that have a structure of their own (of a room, of what moves, of a character) hit nothing: stairs at the edge of their light |
| `LARP_HAIR_NOISE=0` | hair is drawn with the title's own noise while Ray Reconstruction makes the picture too: a net of small squares over it |
| `LARP_SUN_LEAF_SHADOWS=0` | near leaves throw the shadow of their whole triangles there |
| `LARP_PC_RENDER_RAYS=0` | no structures for rays are built: all are empty |
| `LARP_PC_RENDER_MICROMAPS=0` | the card is not told where leaves and fences have holes: rays ask the program at each |
| `LARP_MIRROR_LEAVES=0` | a reflected ray goes through as few holes in leaves as on a console, takes the next leaf whole, and reads the pictures as coarse |
| `LARP_MIRROR_LEVELS=<0 to 4>` | the pictures on things in mirrors so many levels finer than the title's, not as fine as the finished picture shows them; 0 is the title's own |
| `LARP_MIRROR_TREES=<times>` | how many times as far as in the title rays meet real trees, not simplified ones (4; 1 is the title's own, 16 the most) |
| `LARP_PC_RENDER_COPIES=0` | whoever unlocks a big buffer copies it to the card |
| `LARP_PC_RENDER_WRITTEN=0` | the buffers of the rays' scene are copied whole, not only what the engine wrote of them (`written.rs`) |
| `LARP_PC_DECAL_TILES=0` | the translation of the program that sorts tiles for decals, which takes a tile of two objects for one on a card with waves of 32 (`render/decal_tiles.rs`) |
| `LARP_PC_RAY_SCENE_AHEAD=0`, `=turns` | the engine's step that goes through what rays can hit waits for each thing's memory (`engine/ray_scene.rs`); in every second frame only, and the log tells both apart |
| `LARP_PC_BESIDE=<number>` | which of the title's passes are computed beside its drawing, a bit each (`0xFFFF` all, `0` none; the title's is `0xDE4F`) (`engine/beside.rs`) |
| `LARP_PC_BESIDE_SHARED=0` | with more than five recording threads none of the engine's passes are computed beside its drawing; else those threads share contexts for the compute queues (`engine/beside_shared.rs`) |
| `LARP_PC_JOB_WORKERS=8x8` | how many workers the engine's two pools have, 8 and 5 of its own (`engine/jobs.rs`) |
| `LARP_PC_CHIPS=any` | on a processor of two chips the threads go wherever Windows has room, as before; else the update thread and the workers have the second chip once the world is drawn, and all others the first. `one`, `two` (the other way round) and `swapped` (the default where each chip has 16 threads) name a place (`engine/turns.rs`) |
| `LARP_PC_DRIVER_THREADS=one`, `two` | the threads on which the driver compiles again beside the game have the last core of the workers' chip, or the last two (`engine/driver_threads.rs`); else they go where all others go |
| `LARP_PC_TURNS=[<seconds>[+<after>]:]<way>/<way>` | ways to spread the engine's threads over the processor, by turns: `usual`, `workers=8x8`, `chips=any`, `one`, `two`, `swapped`, `driver=one`, `two` (as `LARP_PC_DRIVER_THREADS`), `barriers=draws`, `dispatches`, `every` (each of these waits on the card for all before it), `beside=off` (nothing of the engine's is computed beside its drawing), `old=waits`, `lists`, `depth`, `end`, `all` (as `LARP_PC_RENDER_EXACT_WAITS=0`, `LARP_PC_RENDER_LEAN_LISTS=0`, `LARP_PC_RENDER_HAND_ALL=1` and without `LARP_PC_RENDER_OVERLAP` for as long as the turn is); the log tells what the frames of each took (`engine/turns.rs`) |
| `LARP_PC_JOB_TRACE=<file>[,<seconds>[,<frames>]]` | every job, wait and wake of the engine's threads for so many frames (40), so long (90) after the world was first drawn, in a file (`engine/job_trace.rs`; about 0.5 MB a frame) |
| `LARP_PC_RENDER_TAPE=0`, `=2` | whoever records a job makes the driver's calls (and asks it for the size of each update of a structure); every list goes over a tape, for tests |
| `LARP_PC_RENDER_TIMES=1`, `=2`, `=3` | the card's clock (`=3`: each program of the path traced light by itself, which then runs beside no other) |
| `LARP_PC_RENDER_TIMES_NAMED=<n>` | how many kinds of work it names (36, and 14 kinds of draws) |
| `LARP_PC_RENDER_EXACT_WAITS=0` | every wait the engine asks for is one for everything |
| `LARP_PC_RENDER_HAND_ALL=1` | a depth texture shaders write is copied to its twins whole each time, also in front of programs that write all of it ("Barriers") |
| `LARP_PC_RENDER_ROWS_ALL=1` | whatever the card writes into plain rows goes to the title's memory at the frame's end, whether anybody there can read it or not ("What the processor reads") |
| `LARP_PC_RENDER_RINGS=0` | the bounds of the particles stay in the title's memory, across the bus |
| `LARP_PC_RENDER_OVERLAP=1` | Ray Reconstruction and what follows it in a frame run beside the next frame ("Present"); `says`: and the log has all that stands in the way; a folder: and files of what the lists touch |
| `LARP_PC_RENDER_RUNS_ON=0` | with it: the engine begins a frame only when the card is done with all of the one before the last, its end too |
| `LARP_MESH_TRIM=0` | mesh programs hand on what no pixel program reads ("Outputs that nothing reads"); `all`: also those of which the card holds eight and more leave it out |
| `LARP_MESH_PACK=0` | mesh programs hand on values of 16 bits in 32 |
| `LARP_PC_RENDER_TITLES=1`, `=<hash>+<hash>` | the translations run in the place of the compute and pixel programs we wrote ourselves, all or these ("A program both ways") |
| `LARP_NATIVE_MESHES=0` | the translations run in the place of the mesh programs written by hand ("Mesh programs written by hand") |
| `LARP_PC_RENDER_LEAN_LISTS=0` | a list for graphics begins with a wait for everything again, though the one before it ended with one, and textures go home and back where the engine only splits a list |
| `LARP_PC_RENDER_CHECK=1` | reads all that lasts back from the card and compares it with the game's memory, for a thing that is missing for a whole run ("Looking at it"); costs some frames a second. `=all`: every difference has its line, not only the first 48 of a kind. `=1,later` and `=all,later`: it waits for `set check on` in a scene, so that loading goes at its usual pace |
| `LARP_PC_RENDER_CACHED_CHECK=1` | looks for what the engine wrote into memory it shares with the card and never said it is done with (slow) |
| `LARP_PC_RENDER_LOOK=<hash>+<hash>+rays` | with a `shot`: what these programs were given, word by word, what they wrote, and all that rays can hit |
| `LARP_PC_RENDER_LOOK=scene` | with a `shot`: which structures there are for rays, of how many triangles (`-structures.txt`), and the lists of what stands where (`-top-….bin`): some hundred KiB, where `rays` keeps all of their memory |
| `LARP_D3D12_DEBUG=1` | the debug layer of Direct3D (very slow) |
| `LARP_D3D12_DRED=1` | when the card is lost: which command of which list it was at, by name; every instance of a ray list is looked at (slow) |
| `LARP_PATH_MORE=0` | with path tracing, the near structure of the rays gets nothing of the one the lamps' rays go through |
| `LARP_PATH_LAMPS=0` | with path tracing, our rays to lamps go through the near structure, not through the one the engine has for its own |
| `LARP_PC_RENDER_KEEP=<frames>` | all that nobody wants any more (pictures, the files' textures, memory and heaps, what structures were built from, places for views) stays for so many frames that count, not six: a card that is no longer lost then, or a driver that no longer crashes, was still at one of them. 60 is enough to tell. With either `LARP_D3D12_DRED` the log names each that goes and the slots that still show it, and what DLSS is given whenever that changes |
| `LARP_PATH_HAZE=0` | what is mirrored lies in no haze |
| `LARP_PATH_PROGRAMS=<folder>` | a program that lies there as `usual/<name>.dxil` (or `large/`) runs instead of ours of that name, to try or measure one without another build; the log names each (`path tracing: a program from there`) |
| `LARP_PATH_REFERENCE=usual`, `large` or both | the reference's program is made with all others, before play as well (its compile line wants the same variables as the start: this one, and `LARP_SCENE` or `LARP_PATH_ASK`); else each start that is asked for it makes it behind the game, a minute and more |
| `LARP_PATH_ASK=0.79,0.5,0.88,0.55;0.8,0.9,0.95,0.97` | the log says what light meets on its way to eight places in each of these two parts of the picture (left, top, right, bottom) |
| `LARP_PC_RENDER_SWAP=<folder>` | `<hash>.<stage>.dxil` in it run in the place of the pack's |
| `LARP_PC_RENDER_EVERY=<frames>` | how often the counts are logged |
| `LARP_PC_RENDER_FETCH_BACK=0` | textures that Windows moved out of the card's memory stay outside; `=<MiB>`: as if so many had been, once |
| `LARP_PC_RENDER_LATE_FILES=<ms>` | every texture of the files comes so much later (to find work that does not wait for one) |
| `LARP_PC_RENDER_LATE_FRAMES=<ms>` | the data of every frame is copied so much later (to find work that does not wait for it) |
| `LARP_PC_RENDER_LOOKS=1` | while a long frame goes on, the log gets the stacks of all threads ("Long frames") |
| `LARP_PC_RENDER_WATCH=<width>x<height>x<format>` | logs every call, in every frame, that writes a texture of this size and format of the card's |

## Its neighbours

| | |
|---|---|
| `system/window.rs` | the window; it hears how large the pictures are |
| `system/memory.rs`, `streamed.rs` | the game's memory; the renderer hears of memory before it goes back (`memory_goes`), and lends the engine's own allocator for the device's few structures |
| `system/files.rs`, `reads.rs` | reads into textures (`landing`, `landed`) |
| `system/ending.rs` | the end when the card is lost, with what is known of it (`crash.rs`) |
| `engine/textures.rs` | the engine's streaming of textures, which names them by handles (`handles.rs`) |
| `frames.rs` | which frame it is, how long one takes at least, what the log says about them |
| `pictures.rs` | pictures of the window for whoever asks |
| `libraries.rs` | what the game asks of the console's graphics libraries: the device, sizes of structures, the few that have a meaning here |
| `driver_profile.rs` | NVIDIA's profile for the program: room for all of its shaders; how busy the card is |
| `src/panels/` | what of ours lies over a picture |

## Not done yet

* What path traced light still lacks to look like a photo, and how to get there: [PHOTOREALISM_PLAN.md](PHOTOREALISM_PLAN.md).
* DLSS, frame generation and ray reconstruction in our lists.
* HDR on a screen that has it: only the shader is tested, and the engine is told that there is none.
