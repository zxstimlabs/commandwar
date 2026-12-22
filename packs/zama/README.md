# Battle of Zama · 202 BC

Choose **New battle → Battle of Zama** or open `/battle?scenario=zama`. Add
`&side=1` for Hannibal or `&spectate=1` to watch the two generals. Set
`&seed=7` to repeat the opening.

To design your own battle, follow [Design a battle using the Zama table](authoring.md).

## At the planning table

- Select or drag a coloured formation. Its gold edge and arrow show its
  front. Infantry hold lines, horsemen use wedges, elephants use ovals and
  reserves use chevrons. Changing formation changes the displayed frontage
  and depth. The outlines are map symbols and have no independent combat rules.
- During preparation, hover over or select a formation to raise its miniature.
  Zoom in to reveal more figures where space permits. Uncertain reports use
  a stamped medallion. Once battle begins, only flat formation markers remain
  on the field, even when you zoom in or select a unit.
- The field measures 2.7 by 1.65 km. Contours are 2 m apart in elevation.
  Hover to read the height and ground cover. Woods halve movement speed and
  obstruct sight. Scrub slows movement by 15% and offers light cover.
- Scroll over a position to zoom the entire table around it. Drag empty space
  on the parchment to select troops. Hold **Alt** while dragging or use
  the middle mouse button to pan. **F** fits the parchment.
  Use the panel button beside **Fit** for a wider view. On small screens,
  hide the panel to reveal the zoom controls.
- In **Army**, click a painted card to select all blocks of that type.
  Click it again to cycle individual blocks, or Shift-click other cards to
  combine groups. The badge counts surviving blocks. Green bars show strength.
  Click the large portrait to read the full report, including fatigue and ammo.
- Choose **Move** or **Attack**, then click a destination or an enemy on the map.
  **Esc** or right-click cancels targeting. **Hold** cancels a movement order.
  **Commanders** opens the wing commanders and **Dispatches** shows the log.
  **Briefing** has the battle plan and army losses.
- Roman bases have ivory trim and red enamel. Carthaginian bases have
  walnut trim and blue enamel.
- Drag a block to see the general reach for it. Pick either layout to have
  an advisor indicate the infantry flank. The advisor also points out the
  flanks when you pause to study the deployment. **Hands on** toggles these gestures.
  They start off when your device requests reduced motion.
- Click the bronze lamp at the upper left to snuff or relight it. Click
  either bronze weight to free that corner, then click it again to pin it.
- Click the compass rose in the upper right, then two map positions to read
  distance and bearing. Click again to start another measurement. **Esc**,
  right-click or click the compass again to return to giving orders.
- **Rome** has 19 blocks. Velites screen the aligned hastati, principes and
  triarii. Leave lanes through the centre and exploit the cavalry advantage.
- **Carthage** has 18 blocks. Four elephant groups lead the mercenaries,
  African troops and veterans. Protect the wings and look for dense ranks.
- Use the first layout button to restore historical positions, facings and
  formations. **Close ranks** pulls the centre together. Both preserve opening
  orders. Select blocks and press **H** to cancel their orders.
- Drag blocks or the general within the dashed area. **Shift** adds to the
  selection, **Q/E** turns it, and **R** cycles the available formations.
  Right-click a destination or a visible enemy to give opening orders.
- Open order reduces elephant charge impact at the cost of melee power.
  Deep ranks strengthen frontal melee but suffer more from elephant charges.
- Select a numbered flag to highlight its cavalry and give the wing a directive.
  For example, choose **Attack objective**, click the map and set **Start**
  to **On signal**. Choose **Advance** and click **Give directive**. Once
  battle begins, send **Advance** to release waiting commanders within reach.

## Draw a plan

Press **P** or choose **Plan**. Select a colour, then use **Quill** to draw
freely, **Arrow** to sketch a route, or **Note** to label a position. Click
an annotation with **Erase** to remove it. **Undo** also reverses erasures.
Choose **Done** or press **Esc** to return to command. Annotations stay on
the terrain through the battle and disappear when you reload. They are
private planning marks and send no orders.

For example, select the Hastati and press **H**. A shield and a hatched
line mark the front of each block ordered to hold. A right-click on open
ground issues a move and a right-click on an enemy issues an attack.
During deployment these become opening orders. The ink arrows show the
intended destinations. The troops move when the battle begins.

## Lay out a line

Select one or more blocks and hold the right mouse button while drawing
across the field. A short line wraps the group into several rows. A long
one spreads them out. A left-to-right stroke faces up the map. Reverse it
or press **X** to flip the front. Hold **Shift** to preserve projected
spacing within a row. Scroll while dragging to cycle the formations each
type knows. Release to deploy, or press **Esc** to discard the preview.
Red marks warn about invalid placement. When you drag a group directly,
it snaps to free space as a group. A turn needs clearance. Cycling
formations skips shapes that would run into a neighbouring unit.

In battle the same gesture sends individual movement orders by courier.
The dashed line marks requested positions. Each unit turns as it marches.
Only deployment sets an exact facing. Scroll changes are also sent by
courier and may arrive separately.

**Begin battle** starts the clock. The same map and orders carry over to the
field table. Hover for names, select to inspect morale and orders, scroll to
zoom and press **F** to fit. **Space** pauses and resumes.

| Key | Playback | Battle time per second |
| --- | --- | --- |
| 1 | Slow | Half a second |
| 2 | Normal (default) | One second |
| 3 | Fast | Four seconds |
| 4 | Very fast | Twenty seconds |
| 5 | Super fast | Two minutes |

Normal runs in real time. At its base marching speed of 1.1 m/s, a block
of hastati covers 66 metres per minute. Equites at 3 m/s cover 180 metres.
Terrain, turns, cohesion and orders can change the actual pace. Super fast
helps test full battles without changing the rules.

In a crowded fight the table separates markers for visible, formed units.
Markers can compress and move up to half their shorter dimension from
their reported centres. This display adjustment leaves simulation positions,
orders and ranges unchanged. A ragged marker indicates a rout.

Amber marks contact at the front. A red edge with one inward point marks
a flank attack. Two points mark an attack from the rear. Each edge lights
independently, so you can see pressure from several directions at once.
Select a formation to read which edges are engaged. A report of melee
without a visible opponent gives no directional cue.

Identified cavalry and elephant charges produce a single impact. A defender
under pressure from several sides stays in place during the animation.
Motion pauses with the battle and respects reduced motion settings.
Mounted troops inflict 25% more morale shock when they charge foot troops
in line formation. This bonus applies on impact, with no direct casualties.

## Historical scope

The opening lines follow [Polybius, Histories XV.9–11](https://penelope.uchicago.edu/Thayer/e/roman/texts/polybius/15%2A.html).
The field is schematic. Block strengths, distances and combat values are
playable approximations. Each elephant block represents a group with handlers
and escorts. Its strength counts people. Open order abstracts passage through
the lines. There is no separate animal panic simulation or scripted outcome.

The pack inherits the Roman rules. Its `art.ron` supplies table images, map,
briefings, miniature artwork and insignia paths. The images are AI-generated artwork. All pack
content is available under [CC BY-SA 4.0](../LICENSE).
