# AD-3456. Design shows declared component layers

The Design diagram groups direct members by the layer in their contract document. ELK draws the frame and routes dependencies through it. Context components and members without a layer stay outside. A layer focus keeps text readable on small screens.

Stored card coordinates still belong to the component owner. The frame follows a manual move. Manual positions can produce overlapping frames. The layout tests cover missing declarations, external components, package boundaries and saved positions.

Selecting a component offers its direct connections. Studio shows the filtered and total counts and keeps all card positions. The full view labels the selected connection. People can switch on every label or inspect the grant.
