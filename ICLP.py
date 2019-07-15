import tkinter as tk
import tkinter.messagebox 

ROOT_WIDTH = 1300
ROOT_HEIGHT = 800
FILLED_COLOUR_BG = "white"
FILLED_COLOUR_BORDER = "black"
BUTTON_COLOUR = "grey"
BUTTON_BORDER_SIZE = 5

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

	def handleMouseMotion(self, event):
		row, column = self._eventCoords(event)
		cell = self.grid[row][column]

		if cell not in self.switched:
			cell.draw()
			self.switched.append(cell)


def function():
	pass

class WindowEditor:

	def CreateFrame(colour):
		global ToolsFrame
		ToolsFrame = tk.Frame(root, bg = colour)
		ToolsFrame.place(relx = 0, rely = 0, relwidth = 0.1, relheight = 1)

	def CreateButton():
		testButton1 = tk.Button(ToolsFrame, text="Red", bg = BUTTON_COLOUR, fg = "red", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.ChangeDrawColour("red"))
		testButton1.place(relx = 0 , rely = 0, relwidth = 0.5, relheight = 0.05)
		testButton2 = tk.Button(ToolsFrame, text="Blue", bg = BUTTON_COLOUR, fg = "blue", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.ChangeDrawColour("blue"))
		testButton2.place(relx = 0.5, rely = 0, relwidth = 0.5, relheight = 0.05)
		testButton3 = tk.Button(ToolsFrame, text="Green", bg = BUTTON_COLOUR, fg = "green", bd = BUTTON_BORDER_SIZE,command = lambda: WindowEditor.ChangeDrawColour("green"))
		testButton3.place(relx = 0, rely = 0.05, relwidth = 0.5, relheight = 0.05)
		testButton4 = tk.Button(ToolsFrame, text="White", bg = BUTTON_COLOUR, fg = "white", bd = BUTTON_BORDER_SIZE, command = lambda: WindowEditor.ChangeDrawColour("white"))
		testButton4.place(relx = 0.5, rely = 0.05, relwidth = 0.5, relheight = 0.05)

	def ChangeDrawColour(colour):
		global FILLED_COLOUR_BG 
		FILLED_COLOUR_BG = colour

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

if (__name__=="__main__"):
	root = tk.Tk()
	root.title("Intergrated Circuit Layout Program")
	MenuSetup()
	WindowEditor.CreateFrame("grey")
	WindowEditor.CreateButton()

	grid = CellGrid(root, 45, 65, 20, cursor = "dotbox")
	grid.place(relx = 0.1, rely=0)

	root.mainloop()



