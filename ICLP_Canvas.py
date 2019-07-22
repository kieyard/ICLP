#imports necassary scripts
import tkinter as tk
import ICLP
import Save_and_Open
import Log
import tempfile

#creates list of drawing coordinates for each layer
Layer_0_Cell_Locations = []
Layer_1_Cell_Locations = []
Layer_2_Cell_Locations = []
Layer_3_Cell_Locations = []


#assigns colours to layers
Layer_0_Colour = "white"
Layer_1_Colour = "blue"
Layer_2_Colour = "red"
Layer_3_Colour = "green"

#sets current layer up
Current_Layer = 0
Current_Layer_Colour = ""
Cell_Border_Colour = "black"

#used to count the number of the object drawn
objCount = 0

#list of coords for objects drawn
Layer_0_List = []
Layer_1_List = []
Layer_2_List = []
Layer_3_List = []


#used to change layer colour depening on passed in number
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

#calls Add_To_Layer function for the layer thats currently active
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


#save layer info to file
def Add_To_Layer(column, row, layer, layerName):
  CellData = [str(column) + "," + str(row)]
  if CellData not in layer:
    layer.append(CellData)
    print (layer)
    Save_and_Open.SaveFile("testfile", layerName, layer)
  else:
    print("This Cell Has Already Been Added to Layer")


#makes canvas
class CanvasMaker(tk.Tk):
    def __init__(self, master):
        
        self.x = self.y = 0
        self.canvas = tk.Canvas(master,  cursor="cross")
        self.canvas.place(relx = 0.1, rely=0.1, relwidth = 0.9, relheight = 0.8)
        self.canvas.bind("<ButtonPress-1>", self.on_button_press)
        self.canvas.bind("<B1-Motion>", self.on_move_press)
        self.canvas.bind("<ButtonRelease-1>", self.on_button_release)
        self.rect = None
        self.start_x = None
        self.start_y = None
        self.curX = 0
        self.curY = 0

    #starts creating rectangle
    def on_button_press(self, event):
        # save mouse drag start position
        self.start_x = event.x
        self.start_y = event.y

        # create rectangle if not yet exist
        #if not self.rect:
        self.rect = self.canvas.create_rectangle(self.x, self.y, 1, 1, fill=Current_Layer_Colour)

    #continually draws frames while mouse is beung dragged
    def on_move_press(self, event):
        self.curX, self.curY = (event.x, event.y)

        # expand rectangle as you drag the mouse
        self.canvas.coords(self.rect, self.start_x, self.start_y, self.curX, self.curY)


    #gets start and final coords of rectangle drawn and saves to list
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

#creates canvas
def CreateCanvas(root, scale=1): 
  Set_Current_Layer_Colour(0)
  grid = CanvasMaker(root)

