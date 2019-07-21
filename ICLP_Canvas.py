import tkinter as tk
import ICLP
import Save_and_Open
import Log
import tempfile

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

objCount = 0

Layer_0_List = []
Layer_1_List = []
Layer_2_List = []
Layer_3_List = []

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

'''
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

'''

#import tkinter as tk 

class ExampleApp(tk.Tk):
    def __init__(self, master):
        
        self.x = self.y = 0
        self.canvas = tk.Canvas(master, width=512, height=512, cursor="cross")
        self.canvas.place(relx = 0.1, rely=0.1, relwidth = 0.9, relheight = 0.8)
        self.canvas.bind("<ButtonPress-1>", self.on_button_press)
        self.canvas.bind("<B1-Motion>", self.on_move_press)
        self.canvas.bind("<ButtonRelease-1>", self.on_button_release)
        self.rect = None
        self.start_x = None
        self.start_y = None
        self.curX = 0
        self.curY = 0


    def on_button_press(self, event):
        # save mouse drag start position
        self.start_x = event.x
        self.start_y = event.y

        # create rectangle if not yet exist
        #if not self.rect:
        self.rect = self.canvas.create_rectangle(self.x, self.y, 1, 1, fill=Current_Layer_Colour)

    def on_move_press(self, event):
        self.curX, self.curY = (event.x, event.y)

        # expand rectangle as you drag the mouse
        self.canvas.coords(self.rect, self.start_x, self.start_y, self.curX, self.curY)



    def on_button_release(self, event):
        global objCount
        obj_data = [objCount , self.start_x , self.start_y , self.curX , self.curY , Current_Layer]
        objCount = objCount + 1
        print(obj_data)
        print(objCount)
        if Current_Layer == 0:
          Layer_0_List.append(obj_data)
        elif Current_Layer == 1:
          Layer_1_List.append(obj_data)
        elif Current_Layer == 2:
          Layer_2_List.append(obj_data)
        elif Current_Layer == 3:
          Layer_3_List.append(obj_data)
        else:
          return


'''if __name__ == "__main__":
    app = ExampleApp()
    app.mainloop()'''

#if (__name__=="__main__"):
def CreateCanvas(root, scale=1): 
  Set_Current_Layer_Colour(0)
  #grid = CellGrid(root, 35, 65, 20*scale)
  grid = ExampleApp(root)
  #grid.place(relx = 0.1, rely=0.1, relwidth = 0.9, relheight = 0.8)
