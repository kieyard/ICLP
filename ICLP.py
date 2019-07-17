'''
USEFUL SITES
https://www.tutorialspoint.com/python3/python_gui_programming.htm
https://stackoverflow.com/questions/30023763/how-to-make-an-interactive-2d-grid-in-a-window-in-python
'''

import tkinter as tk
import tkinter.messagebox 

Settings = {}

def AssignSettings():
	#some basic settings (to later be loaded from txt doc and changed from setup menu later on)
	global ROOT_WIDTH
	ROOT_WIDTH = Settings.get('ROOT_WIDTH')
	global ROOT_HEIGHT
	ROOT_HEIGHT = Settings.get('ROOT_HEIGHT')
	global FILLED_COLOUR_BG 
	FILLED_COLOUR_BG = Settings.get('FILLED_COLOUR_BG')
	global FILLED_COLOUR_BORDER 
	FILLED_COLOUR_BORDER = Settings.get('FILLED_COLOUR_BORDER')
	global BUTTON_COLOUR 
	BUTTON_COLOUR = Settings.get('BUTTON_COLOUR')
	global BUTTON_BORDER_SIZE 
	BUTTON_BORDER_SIZE = Settings.get('BUTTON_BORDER_SIZE')
	global FRAME_COLOUR 
	FRAME_COLOUR = Settings.get('FRAME_COLOUR')
	global FRAME_BORDER_COLOUR 
	FRAME_BORDER_COLOUR = Settings.get('FRAME_BORDER_COLOUR')
	


def OpenSettings():
	SettingsDoc = open("C:/Users/kyard/OneDrive/Documents/GitHub/ICLP/Settings.txt","r")
	for setting in SettingsDoc:
		print (setting)
		(key, value) = setting.split("\t")
		Settings[key] = value[:-1]
	print (Settings) 

Scale = 1

#is a list of events that have occured so they can be undone with 'Undo' later on 
#test setup for ChangeDrawColour
def AppendHistoryLog(func):
	HistoryLog = open('HistoryLog.txt','a')#need to change to your local folder
	HistoryLog.write(func + '\n')
	HistoryLog.close()
	print("entry has been added")
	

#goes through HistoryLog and undos the last event appended 
def Undo():
	pass

#creates the indervidual cells for the grid buy drawing rectangles of the new colour where the old ones were 
class Cell():

	def __init__(self, master, x, y, size):
		""" Constructor of the object called by Cell(...) """
		self.master = master
		self.abs = x
		self.ord = y
		self.size= size
		self.fill= True


	def draw(self):
		""" order to the cell to draw its representation on the canvas """
		if self.master != None :
			fill = FILLED_COLOUR_BG
			outline = FILLED_COLOUR_BORDER

			xmin = self.abs * self.size
			xmax = xmin + self.size
			ymin = self.ord * self.size
			ymax = ymin + self.size

			self.master.create_rectangle(xmin, ymin, xmax, ymax, fill = fill, outline = outline)


#used to set up the original cells and to detect mouse click and movement to change cell colours(works with class cell)
class CellGrid(tk.Canvas):
	def __init__(self,master, rowNumber, columnNumber, cellSize, *args, **kwargs):
		tk.Canvas.__init__(self, master, width = cellSize * columnNumber , height = cellSize * rowNumber, *args, **kwargs)

		self.cellSize = cellSize

		self.grid = []
		for row in range(rowNumber):

			line = []
			for column in range(columnNumber):
				line.append(Cell(self, column, row, cellSize))

			self.grid.append(line)

		#memorize the cells that have been modified to avoid many switching of state during mouse motion.
		self.switched = []

		#bind click action
		self.bind("<Button-1>", self.handleMouseClick)  
		#bind moving while clicking
		self.bind("<B1-Motion>", self.handleMouseMotion)
		#bind release button action - clear the memory of midified cells.
		self.bind("<ButtonRelease-1>", lambda event: self.switched.clear())

		self.draw()

	def draw(self):
		for row in self.grid:
			for cell in row:
				cell.draw()

	def _eventCoords(self, event):
		row = int(event.y / self.cellSize)
		column = int(event.x / self.cellSize)
		return row, column

	def handleMouseClick(self, event):
		row, column = self._eventCoords(event)
		cell = self.grid[row][column]
		cell.draw()
		#add the cell to the list of cell switched during the click
		self.switched.append(cell)
		WindowEditor.OutputToLog("Cell " + str(row) + "," + str(column) + " has been coloured in " + FILLED_COLOUR_BG)


	def handleMouseMotion(self, event):
		row, column = self._eventCoords(event)
		cell = self.grid[row][column]

		if cell not in self.switched:
			cell.draw()
			self.switched.append(cell)
			WindowEditor.OutputToLog("Cell " + str(row) + "," + str(column) + " has been coloured in " + FILLED_COLOUR_BG)


#temp function for file and edit menu buttons
def function():
	pass


#used to setup toolFrame and Buttons in ToolFrame
class WindowEditor:

	def CreateCanvas():
		WindowEditor.ChangeDrawColour("white")
		grid = CellGrid(root, 45, 65, int(20*Scale), cursor = "dotbox")
		grid.place(relx = 0.1, rely=0.1, relwidth = 0.8, relheight = 0.8)

	def CreateToolsFrame():
		ToolsFrame = tk.Frame(root, bg = FRAME_COLOUR, highlightbackground = FRAME_BORDER_COLOUR, highlightthickness=5)
		ToolsFrame.place(relx = 0, rely = 0, relwidth = 1, relheight = 0.1)

		SelectColourButton = tk.Button(ToolsFrame, text = "Colour Frame", bg = BUTTON_COLOUR, fg = "white", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.CreateColourFrame())
		SelectColourButton.place(relx = 0, rely = 0, relwidth = 0.1, relheight = 0.5)

		BlankButton = tk.Button(ToolsFrame, text = "Blank Frame", bg = BUTTON_COLOUR, fg = "white", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.CreateBlankFrame())
		BlankButton.place(relx = 0, rely = 0.5, relwidth = 0.1, relheight = 0.5)

		ClearCanvasButton = tk.Button(ToolsFrame, text = "Clear Canvas", bg = BUTTON_COLOUR, fg = "white", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.CreateCanvas())
		ClearCanvasButton.place(relx = 0.1, rely = 0, relwidth = 0.1, relheight = 0.5)		

		ZoomInButton = tk.Button(ToolsFrame, text = "+", bg = BUTTON_COLOUR, fg = "white", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.zoom(1))
		ZoomInButton.place(relx = 0.1, rely = 0.5, relwidth = 0.05, relheight = 0.5)

		ZoomOutButton = tk.Button(ToolsFrame, text = "-", bg = BUTTON_COLOUR, fg = "white", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.zoom(-1))
		ZoomOutButton.place(relx = 0.15, rely = 0.5, relwidth = 0.05, relheight = 0.5)

		WindowEditor.OutputToLog("Tools Frame Opened")

	def CreateBlankFrame():
		BlankFrame = tk.Frame(root, bg = FRAME_COLOUR, highlightbackground = FRAME_BORDER_COLOUR, highlightthickness=5)
		BlankFrame.place(relx = 0, rely = 0.1, relwidth = 0.1, relheight = 1)		
		
		WindowEditor.OutputToLog("Blank Frame Opened")

	def CreateColourFrame():
		ColourFrame = tk.Frame(root, bg = FRAME_COLOUR, highlightbackground = FRAME_BORDER_COLOUR, highlightthickness=5)
		ColourFrame.place(relx = 0, rely = 0.1, relwidth = 0.1, relheight = 1)
		
		RedButton = tk.Button(ColourFrame, text="Red", bg = BUTTON_COLOUR, fg = "red", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.ChangeDrawColour("red"))
		RedButton.place(relx = 0 , rely = 0, relwidth = 0.5, relheight = 0.05)
		
		BlueButton = tk.Button(ColourFrame, text="Blue", bg = BUTTON_COLOUR, fg = "blue", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.ChangeDrawColour("blue"))
		BlueButton.place(relx = 0.5, rely = 0, relwidth = 0.5, relheight = 0.05)
		
		GreenButton = tk.Button(ColourFrame, text="Green", bg = BUTTON_COLOUR, fg = "green", bd = BUTTON_BORDER_SIZE,command = lambda: WindowEditor.ChangeDrawColour("green"))
		GreenButton.place(relx = 0, rely = 0.05, relwidth = 0.5, relheight = 0.05)
		
		WhiteButton = tk.Button(ColourFrame, text="White", bg = BUTTON_COLOUR, fg = "white", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.ChangeDrawColour("white"))
		WhiteButton.place(relx = 0.5, rely = 0.05, relwidth = 0.5, relheight = 0.05)

		WindowEditor.OutputToLog("Colour Frame Opened")

	def RefreshCanvas():
		
		
	def zoom(dir):
		global Scale
		Scale = Scale*(1.2**dir)
		WindowEditor.CreateCanvas()
		if dir == 1:
			WindowEditor.OutputToLog("Zoom In")
		else:
			WindowEditor.OutputToLog("Zoom Out")

	def CreateLayerFrame():
		LayerFrame = tk.Frame(root, bg = FRAME_COLOUR, highlightbackground = FRAME_BORDER_COLOUR, highlightthickness=5)
		LayerFrame.place(relx = 0.9, rely = 0.1, relwidth = 0.1, relheight = 1)
		
		
		##################################################################################################
		################################### your shit here charlie boi ###################################
		##################################################################################################

	def CreateLogFrame():
		LogFrame = tk.Frame(root, bg = FRAME_COLOUR, highlightbackground = FRAME_BORDER_COLOUR, highlightthickness=5)
		LogFrame.place(relx = 0.1, rely = 0.9, relwidth = 0.8, relheight = 0.1)	

		global Log 
		Log = tk.Label(LogFrame, justify = tk.LEFT, anchor = "w")
		Log.place(relx = 0, rely = 0, relwidth = 1, relheight =1)
		#Log["text"] = "hello world"
		global LogOutput 
		LogOutput = ["Log Created \n"]

	def OutputToLog(LogEntry):
		if (len(LogOutput) >= 5):
			del LogOutput[0]
			LogOutput.append(LogEntry + "\n")
		else:
			LogOutput.append(LogEntry + "\n")

		LogText = ""
		for i in range(len(LogOutput)):
			LogText = LogText + LogOutput[i]

		Log["text"] = LogText



	#changes the colour the cell is changed to depending on what button has been clicked
	def ChangeDrawColour(colour):
		global FILLED_COLOUR_BG 
		#AppendHistoryLog("ChangeDrawColour(" + FILLED_COLOUR_BG +")")
		FILLED_COLOUR_BG = colour
		WindowEditor.OutputToLog("Colour changed to " + colour)


#sets up file and edit menus at the top of window as well as drop down options (undo and redo needs to be functioning at some point, probs better sooner than later)
def MenuSetup():
	# creating a root menu to insert all the sub menus
	root_menu = tk.Menu(root)
	root.config(menu = root_menu, width = ROOT_WIDTH, height = ROOT_HEIGHT)

	# creating sub menus in the root menu
	file_menu = tk.Menu(root_menu) # it intializes a new su menu in the root menu
	root_menu.add_cascade(label = "File", menu = file_menu) # it creates the name of the sub menu
	file_menu.add_command(label = "New file.....", command = function) # it adds a option to the sub menu 'command' parameter is used to do some action
	file_menu.add_command(label = "Open files", command = function)
	file_menu.add_separator() # it adds a line after the 'Open files' option
	file_menu.add_command(label = "Exit", command = root.quit)

	# creting another sub menu
	edit_menu = tk.Menu(root_menu)
	root_menu.add_cascade(label = "Edit", menu = edit_menu)
	edit_menu.add_command(label = "Undo", command = function)
	edit_menu.add_command(label = "Redo", command = function)


#runs the functions and sets up the program
if (__name__=="__main__"):
	OpenSettings()
	AssignSettings()

	root = tk.Tk()
	root.title("Intergrated Circuit Layout Program")
	MenuSetup()

	
	WindowEditor.CreateLayerFrame()
	WindowEditor.CreateLogFrame()
	WindowEditor.CreateToolsFrame()
	WindowEditor.CreateColourFrame()
	WindowEditor.CreateCanvas()

	root.mainloop()



