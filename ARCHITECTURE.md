# Nominal 0.4.1 engine notes

## State and coordinates

The library runs without a window or GPU. Sim owns the fixed 60 Hz clock, ship, suit, tools, turret and debris. The executable uses Bevy App and ECS to host the game and renderer. Desktop events issue actions and fixed-step inputs. The CLI, replay and tests exercise the same simulation.

The primary hull occupies a 448 × 192 × 512 grid of 5 cm cells. Each byte stores a material. Bricks contain 8³ contiguous bytes. The CPU retains a design mask to locate an opening for spraying foam. No tool copies original materials from the mask. The retractable hatch stores its own cells, including cuts, between moves.

Flight holds world position in metres, orientation, velocity and world angular velocity. Body commands produce bounded angular acceleration with greater authority about the roll axis. A scaled-axis quaternion integrates spin even with the drive off. This is an approximate axis response with fixed coefficients. There is no live inertia tensor or gyroscopic coupling. The brake applies bounded opposing acceleration. The pilot is carried by the parent frame. The gate test sweeps the segment between physics ticks.

## Components and controls

The inline manifest owns the axial collars. A starboard port on the distribution bay feeds the T adapter and a side-mounted weapon pod. The gun has a pod ID, pack, terminal, physical conductor and switchable circuit. Its berth and cable geometry are authored in ship.rs. This applies to the stock ship only. Ships from the yard are described next.

Material IDs 15 through 18 carry four 32-column character surfaces. The CPU builds a glyph atlas and screen state in hud.rs. The trace shader samples the exact ray hit inside each voxel face at eight glyph pixels per cell axis. The visor pass is independent. Sim::point intersects the same planes and Sim::click maps local coordinates to circuit rows. Material IDs 19 through 21 are physical grip voxels. The breaker and station latches rotate between two discrete positions. Station actions stay in first person.

The gun uses clamped yaw and elevation. The exterior rail pair uses oriented box intersections in the traversal shader, sharing the same pivot as the sight. A shot checks barrel clearance, tests the nearest range sphere, applies recoil and requests a temporary bus load. The power solver distributes surplus and deficit among connected packs, then evaluates isolated loads. Sustained unmet demand trips the master. A weapon requires a main feed.

## Yard-built ships

parts.rs holds the catalog and Design, a list of parts with a tile position and quarter turns. Ports, footprints and tiles that must stay clear are data on Kind. Design::fits is the only placement rule, used by the editor and the file loader. yard.rs turns a Design into voxels. Parts are drawn in local cells and turned by Pen. Shells stop short of the tile edge and only mated ports are bridged, so neighbors that are not joined stay separate bodies. Copper is laid last, along a route that does not depend on how parts are turned.

Both kinds of ship produce the same Ship. Each pod has a Mount with its console, screen, grip, seat, battery and feed cells. Ship::inspect floods copper from each reactor and calls the island with the most working reactors the bus. Circuits that share a row switch together. The two kinds differ in lighting zones, which are tiles or Z ranges, and in handling, which follows from mass and moment for yard ships and is fixed for stock.

editor.rs has the camera, picking and edits, without window types. Picking tests tile boxes so the previewed part cannot get under the mouse. Each change assembles a whole new ship, and Volume::succeed uploads only the bricks that differ. To add a part, extend Kind, draw it in yard.rs and run the yard tests, which mate every part on every side and check that nothing is loose.

## Fracture and sealing

Subtractive actions run a six-neighbor connectivity pass. The group containing the bridge anchor stays in the parent frame, falling back to the largest group if that cell is lost. Other groups of at least 32 cells enter a bounded dense atlas. Linear velocity includes the parent angular contribution at the bounding-box center plus a small separation impulse. Spin inherits parent angular velocity plus a tumble. The GPU transforms rays into each moving grid and compares nearest hits for primary, shadow and indirect rays. Suit collision uses the same transforms. Large cuts can stall a frame. Atlas ranges are reclaimed on reset.

A collar saw removes a predefined slice at a joint. The same connectivity code handles freeform laser cuts. Foam creates solid material 14 even in empty space. If a bead overlaps surviving material in the original mount of a nearby aligned body, the body snaps back using only its actual surviving cells. The approach approximates adhesive capture. It does not solve rigid-body constraints. After 45 seconds the batch expires and connectivity runs again. Foam cannot substitute for copper, power packs or console cores. Moving hatches while sealing is experimental because expiry locations are ship-relative.

## Rendering

The wgpu compute pass traverses the main grid with empty-brick skipping. Direct sun uses shadow rays, with cabin fixture samples, approximate bounce light and temporal accumulation. Motion and changing screens reset history. The resolve pass performs limited bilateral filtering, glow, tone mapping and visor composition. Only changed hull bricks and newly packed debris require geometry uploads. The display pass letterboxes the internal image. The Apple build targets Metal through wgpu. The automated graphics test runs offscreen on Linux using Vulkan.


## Mac startup

Graphics initialization waits for the first redraw. Each stage is logged by diagnostics.rs. An initialization panic is caught before returning to the native event loop, leaving the window available for closing. A native termination outside Rust may still end the process.

The Mac default removes indirect-light and reflection code before shader compilation. Secondary shadow rays in compact mode traverse the main hull. Primary rays still include the carriage and moving debris. Both paths use a 16-byte normal field in the hit structure to avoid packed float3 math in generated Metal. The renderer catches pipeline validation and internal errors and retries the other pipeline once. The full path is selectable with --full and the compact path with --compact.
