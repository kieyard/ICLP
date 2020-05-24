#imports necassary scipts
import tkinter as tk
import Setup_Palette
import ICLP_Canvas
import Log

#temp function for menus to call until other fucntions are created
def function():
	Log.OutputToLog("This Function Is Still Being Setup")


#sets up file and edit menus at the top of window as well as drop down options (undo and redo needs to be functioning at some point, probs better sooner than later)
def MenuSetup(root):

	root_menu = tk.Menu(root)
	root.config(menu = root_menu)



	########	FILE MENU		########
	file_menu = tk.Menu(root_menu) 
	root_menu.add_cascade(label = "File", menu = file_menu)

	file_menu.add_command(label = "New File", command = function) 
	file_menu.add_command(label = "Open File", command = function)

	file_menu.add_separator() 
	file_menu.add_command(label = "Close File", command = function) 
	file_menu.add_command(label = "Save", command = function)
	file_menu.add_command(label = "Save As", command = function) 

	file_menu.add_separator() 
	file_menu.add_command(label = "Import", command = function)
	file_menu.add_command(label = "Export", command = function) 

	file_menu.add_separator() 
	file_menu.add_command(label = "Print", command = function)
	file_menu.add_command(label = "Print Preview", command = function) 
	file_menu.add_command(label = "Print Setup", command = function)

	file_menu.add_separator() 
	file_menu.add_command(label = "Recent Docs", command = function) 

	file_menu.add_separator() 
	file_menu.add_command(label = "Exit", command = root.quit)



	########	EDIT MENU 		#######
	edit_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Edit", menu = edit_menu)

	edit_menu.add_command(label = "Undo", command = function)
	edit_menu.add_command(label = "Redo", command = function)

	edit_menu.add_separator()
	edit_menu.add_command(label = "Cut", command = function)
	edit_menu.add_command(label = "Copy", command = function)
	edit_menu.add_command(label = "Paste", command = function)
	edit_menu.add_command(label = "Paste To Layer", command = function)
	edit_menu.add_command(label = "Clear", command = function)
	edit_menu.add_command(label = "Duplicate", command = function)

	edit_menu.add_separator()
	edit_menu.add_command(label = "Select All", command = function)
	edit_menu.add_command(label = "Deselect All", command = function)

	edit_menu.add_separator()
	edit_menu.add_command(label = "Find", command = function)
	edit_menu.add_command(label = "Find Next", command = function)
	edit_menu.add_command(label = "Find Previous", command = function)



	#######		VIEW MENU 		######
	view_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "View", menu = view_menu)

	view_menu.add_command(label = "Grid", command = function)
	view_menu.add_command(label = "Origin", command = function)
	view_menu.add_command(label = "Home", command = function)

	view_menu.add_separator()
	zoom_menu = tk.Menu(view_menu)
	view_menu.add_cascade(label = "Zoom", menu = zoom_menu)

	zoom_menu.add_command(label = "Mouse", command = function)
	zoom_menu.add_command(label = "In", command = function)
	zoom_menu.add_command(label = "Out", command = function)
	zoom_menu.add_command(label = "To Selected", command = function)

	view_menu.add_separator()
	pan_menu = tk.Menu(view_menu)
	view_menu.add_cascade(label = "Pan", menu = pan_menu)

	pan_menu.add_command(label = "To Selected", command = function)
	pan_menu.add_command(label = "Left", command = function)
	pan_menu.add_command(label = "Right", command = function)
	pan_menu.add_command(label = "Up", command = function)
	pan_menu.add_command(label = "Down", command = function)

	pan_menu.add_separator()
	pan_menu.add_command(label = "Full Left", command = function)
	pan_menu.add_command(label = "Full Right", command = function)
	pan_menu.add_command(label = "Full Up", command = function)
	pan_menu.add_command(label = "Full Down", command = function)

	view_menu.add_separator()
	layers_menu = tk.Menu(view_menu)
	view_menu.add_cascade(label = "Layers", menu = layers_menu)

	layers_menu.add_command(label = "Show All", command = function)
	layers_menu.add_command(label = "Hide All", command = function)

	view_menu.add_separator()
	view_menu.add_command(label = "Toolbars", command = function)



	#######		DRAW MENU 		######
	draw_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Draw", menu = draw_menu)

	draw_menu.add_command(label = "Move By", command = function)
	draw_menu.add_command(label = "Rotate", command = function)

	flip_menu = tk.Menu(draw_menu)
	draw_menu.add_cascade(label = "Flip", menu = flip_menu)

	flip_menu.add_command(label = "Horizontal", command = function)
	flip_menu.add_command(label = "Vertical", command = function)

	draw_menu.add_separator()
	draw_menu.add_command(label = "Merge", command = function)
	draw_menu.add_command(label = "Group", command = function)
	draw_menu.add_command(label = "Ungroup", command = function)

	draw_menu.add_separator()
	draw_menu.add_command(label = "Pick Layer", command = function)



	#######		CELL MENU 		######
	cell_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Cell", menu = cell_menu)

	cell_menu.add_command(label = "New", command = function)
	cell_menu.add_command(label = "Open", command = function)

	cell_menu.add_separator()
	cell_menu.add_command(label = "Copy", command = function)
	cell_menu.add_command(label = "Rename", command = function)
	cell_menu.add_command(label = "Delete", command = function)
	cell_menu.add_command(label = "Revert Cell", command = function)
	cell_menu.add_command(label = "Close As", command = function)

	cell_menu.add_separator()
	cell_menu.add_command(label = "Instance", command = function)
	cell_menu.add_command(label = "Flatten", command = function)
	cell_menu.add_command(label = "Fabricate", command = function)

	cell_menu.add_separator()
	cell_menu.add_command(label = "Info", command = function)



	#######		SETUP MENU 		######
	setup_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Setup", menu = setup_menu)

	setup_menu.add_command(label = "Palette", command = lambda: Setup_Palette.ChangePalette())
	setup_menu.add_command(label = "Application", command = function)
	setup_menu.add_command(label = "Design", command = function)
	setup_menu.add_command(label = "Layers", command = function)
	setup_menu.add_command(label = "Constraints", command = function)



	#######		TOOLS MENU 		######
	tools_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Tools", menu = tools_menu)

	tools_menu.add_command(label = "Ruler", command = function)
	tools_menu.add_command(label = "Clear Ruler", command = function)



	#######		WINDOW MENU 		######
	window_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Window", menu = window_menu)

	window_menu.add_command(label = "Cascade", command = function)
	window_menu.add_command(label = "Tile Horizontally", command = function)
	window_menu.add_command(label = "Tile Vertically", command = function)
	window_menu.add_command(label = "Arrange Icons", command = function)



	#######		HELP MENU 		######
	help_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Help", menu = help_menu)

	help_menu.add_command(label = "User Guide", command = function)
	help_menu.add_command(label = "About", command = function)

	help_menu.add_separator()
	help_menu.add_command(label = "Support", command = function)




def setupKeyBindings(canvas):
	canvas.bind("<ButtonPress-1>", lambda event: ICLP_Canvas.onButton(event))
	canvas.bind("<B1-Motion>", lambda event: ICLP_Canvas.onMove(event))
	canvas.bind("<ButtonRelease-1>", lambda event: ICLP_Canvas.onRelease(event))

	canvas.bind('<Left>',  lambda event: canvas.xview_scroll(-1, "units"))
	canvas.bind('<Right>', lambda event: canvas.xview_scroll( 1, "units"))
	canvas.bind('<Up>',    lambda event: canvas.yview_scroll(-1, "units"))
	canvas.bind('<Down>',  lambda event: canvas.yview_scroll( 1, "units")) 

	canvas.bind('<Control-MouseWheel>', lambda event: ICLP_Canvas.scrollWheel(event))
	canvas.bind('<MouseWheel>',lambda event: canvas.yview_scroll(int(-1*(event.delta/120)), "units"))

	canvas.bind("<Delete>", lambda event: ICLP_Canvas.DeleteRect())

'''
File>New 				Ctrl+N
File>Open				Ctrl+O
File>Close				Ctrl+W
File>Save				Ctrl+S
File>SaveAs
File>Import
File>Export
File>Print				Ctrl+P
File>PrintPreview
File>PrintSetup
File>RecentDocs
File>Exit


Edit>Undo 				Ctrl+Z
Edit>redo 				Ctrl+Y
Edit>Cut				Ctrl+X
Edit>Copy				Ctrl+C
Edit>Paste				Ctrl+V
Edit>PasteToLayer	 	Alt+V
Edit>Clear				Del / Backspace
Edit>Duplicate			Ctrl+D
Edit>SelectAll			Ctrl+A
Edit>DeselectAll		Alt+A
Edit>Find				Ctrl+F
Edit>FindNext			F
Edit>FindPrevious		P


View>Grid
View>Origin
View>Home				Home
View>Zoom>Mouse			Z
View>Zoom>in 			+
View>Zoom>Out			-
View>Zoom>ToSelected	W
View>Pan>ToSelected		Y
View>Pan>Left			<--
View>Pan>Right			-->
View>Pan>Up 			UpArrow
View>Pan>Down 			DownArrow
View>Pan>FullLeft		Shift+<--
View>Pan>FullRight		Shift+-->
View>Pan>FullUp			Shift+UpArrow
View>Pan>FullDown		Shift+DownArrow
View>Layers>ShowAll
View>Layers>HideAll
View>Toolbars


Draw>MoveBy
Draw>Rotate				R
Draw>Flip>Horizontal	H
Draw>Flip>Vertical		V
Draw>Merge
Draw>Group				Ctrl+G
Draw>Ungroup			Ctrl+U
Draw>PickLayer			A


Cell>New 				N
Cell>Open				O
Cell>Copy				C
Cell>Rename				T
Cell>Delete				B
Cell>RevertCell
Cell>CloseAs
Cell>Instance			I / Ins
Cell>Flatten
Cell>Fabricate
Cell>Info


Setup>Palette
Setup>Application
Setup>Design
Setup>Layers
Setup>Constraints 


Tools>Ruler
Tools>ClearRuler


Window>Cascade
Window>TileHorizontally
Window>TileVertically
Window>ArrangeIcons


Help>UserGuide
Help>About
Help>Support
'''