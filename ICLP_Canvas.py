import tkinter as tk
import ICLP
import Save_and_Open
import Log

Layer_0_Cell_Locations = []
Layer_1_Cell_Locations = []
Layer_2_Cell_Locations = []
Layer_3_Cell_Locations = []

Layer_0_Colour = "white"
Layer_1_Colour = "blue"
Layer_2_Colour = "red"
Layer_3_Colour = "green"

Current_Layer = 0
Current_Layer_Colour = ""
Cell_Border_Colour = "black"

def Set_Current_Layer_Colour(Layer_Num):
  global Current_Layer_Colour
  global Current_Layer
  if (Layer_Num == 0):
    Current_Layer_Colour = Layer_0_Colour
    Log.OutputToLog("Colour Changed To " + str(Layer_0_Colour))
    Current_Layer = 0
  elif (Layer_Num == 1):
    Current_Layer_Colour = Layer_1_Colour
    Log.OutputToLog("Colour Changed To " + str(Layer_1_Colour))
    Current_Layer = 1
  elif (Layer_Num == 2):
    Current_Layer_Colour = Layer_2_Colour
    Log.OutputToLog("Colour Changed To " + str(Layer_2_Colour))
    Current_Layer = 2
  elif (Layer_Num == 3):
    Current_Layer_Colour = Layer_3_Colour
    Log.OutputToLog("Colour Changed To " + str(Layer_3_Colour))
    Current_Layer = 3
  else:
    print ("Error: Current_Layer_Colour Function Not Working")

def Append_Cell_To_Layer_Locations(column, row):
  if (Current_Layer == 0):
    Add_To_Layer(column, row, Layer_0_Cell_Locations, "Layer_0_Cell_Locations")
  elif (Current_Layer == 1):
    Add_To_Layer(column, row, Layer_1_Cell_Locations, "Layer_1_Cell_Locations")
  elif (Current_Layer == 2):
    Add_To_Layer(column, row, Layer_2_Cell_Locations, "Layer_2_Cell_Locations")
  elif (Current_Layer == 3):
    Add_To_Layer(column, row, Layer_3_Cell_Locations, "Layer_3_Cell_Locations")
  else:
    print ("Error: Append_Cell_To_Layer_Locations Function Not Working")

def Add_To_Layer(column, row, layer, layerName):
  CellData = [str(column) + "," + str(row)]
  if CellData not in layer:
    layer.append(CellData)
    print (layer)
    Save_and_Open.SaveFile("testfile", layerName, layer)
  else:
    print("This Cell Has Already Been Added to Layer")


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
      fill = Current_Layer_Colour
      outline = Cell_Border_Colour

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
    Append_Cell_To_Layer_Locations(column, row)
    Log.OutputToLog("Cell " + str(row) + "," + str(column) + " has been coloured in " + Current_Layer_Colour)

  def handleMouseMotion(self, event):
    row, column = self._eventCoords(event)
    cell = self.grid[row][column]

    if cell not in self.switched:
      cell.draw()
      self.switched.append(cell)
      Append_Cell_To_Layer_Locations(column, row)
      Log.OutputToLog("Cell " + str(row) + "," + str(column) + " has been coloured in " + Current_Layer_Colour)



#if (__name__=="__main__"):
def CreateCanvas(root, scale=1): 
  Set_Current_Layer_Colour(0)
  grid = CellGrid(root, 35, 65, 20*scale)
  grid.place(relx = 0.1, rely=0.1, relwidth = 0.9, relheight = 0.8)
