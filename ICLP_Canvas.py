#imports necassary scripts
import tkinter as tk
import ICLP
import Save_and_Open
import Log
import tempfile









#sets current layer up
Current_Layer_Colour = ""

#used to count the number of the object drawn
objCount = 0

#List of objects
objList = []

#used to zoom in and out on the canvas
Scale = 1

#User's current position, changes when the user pans around the canvas
userX = 0
userY = 0









#used to zoom in and out of canvas 
def zoom(dir):  #dir is direction of zoom (-1 is zoom out/1 is zoom in)
  global Scale  #Scale is variable for zoom scale
  Scale = Scale*(1.2**dir)  #scale is changed depending on zoom command
  grid.canvas.delete("all") #clears the canvas
  drawCanvas(scale = Scale, userX = userX, userY = userY) #redraws the canvas using the new scale value and user's pan position for correct drawing
  #if statement to determine correct output to log (for either zoom in/out)
  if dir == 1:
    Log.OutputToLog("Zoomed In. Scale is now " + str(Scale))
  else:
    Log.OutputToLog("Zoom Out. Scale is now " + str(Scale))



#changes layer colour depending on number passed in
def Set_Current_Layer_Colour(colour):
  global Current_Layer_Colour
  Current_Layer_Colour = colour
  Log.OutputToLog("Colour is now " + str(colour))



#sets the user mode (draw, select etc.)
def setMode(mode):
  global Draw
  Draw = False
  global Select
  Select = False
  if (mode == "Draw"):
    Draw = True
    print("set to draw mode")
  elif (mode == "Select"):
    Select = True
    print("set to select mode")
  else:
    print("error setting mode")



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
        self.width = 0
        self.height = 0



    #starts creating rectangle
    def on_button_press(self, event):
        # save mouse drag start position
        self.start_x = event.x
        self.start_y = event.y

        if (Draw == True):
          # create rectangle if not yet exist and if in draw mode
          #if not self.rect:
          self.rect = self.canvas.create_rectangle(self.x, self.y, 1, 1, fill=Current_Layer_Colour, tags = Current_Layer_Colour)
          print ( self.canvas.itemcget(self.rect, "tags"))
          self.checkTags(self.rect)

        elif(Select==True):
          #find closest rectangle to mouse click if in select mode
          self.item = self.canvas.find_closest(event.x, event.y)
          print(self.item)

    #continually draws frames while mouse is being dragged
    def on_move_press(self, event):
        self.curX, self.curY = (event.x, event.y)
        if (Draw == True):
          # expand rectangle as you drag the mouse
          self.canvas.coords(self.rect, self.start_x, self.start_y, self.curX, self.curY)
        elif(Select==True):
          x0,y0,x1,y1 = self.canvas.coords(self.item)
          self.width = x1 - x0
          self.height = y1 - y0
          self.canvas.coords(self.item, self.curX, self.curY, self.curX + self.width, self.curY + self.height)
          
      


    #gets start and final coords of rectangle drawn and saves to list
    def on_button_release(self, event):
        if(Draw == True):
          SaveObjectData(self.rect, self.start_x , self.start_y , self.curX , self.curY)
          print (self.rect)
        elif(Select==True):
          SaveObjectData(self.rect, self.curX, self.curY, self.curX + self.width, self.curY + self.height)
          print("button relesed in select mode")
          print(self.rect)


    def checkTags(self, rect):
      for i in range(1,rect+1):
        print ( "item " + str(i) + " is " + self.canvas.itemcget(i, "tags"))




def SaveObjectData(rect, start_x , start_y , curX , curY):
  global objCount
  for line in objList:
    if (line[0] == rect):
      objList.remove(line)

  obj_data = [rect , Current_Layer_Colour , (start_x+userX)/Scale , (start_y+userY)/Scale , (curX+userX)/Scale , (curY+userY)/Scale ]
  objCount = objCount + 1
  print(obj_data)
  #print(objCount)
  objList.append(obj_data)

#creates canvas
def CreateCanvas(root, scale=1):
  global objList
  objList = []
  Set_Current_Layer_Colour("white")
  global grid

  grid = CanvasMaker(root)
  grid.canvas.delete("all")


    # Draws canvas from current values
def drawCanvas(scale, userX, userY):
    for line in objList:
        grid.rect = grid.canvas.create_rectangle((line[2] + userX)*scale, (line[3] + userY)*scale, (line[4] + userX)*scale, (line[5] + userY)*scale, fill = line[1])



def TestFunctionToDeleteRect3():
  grid.canvas.delete(3)