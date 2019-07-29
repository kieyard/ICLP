#imports necassary scripts
import tkinter as tk
import ICLP
import Save_and_Open
import Log
import tempfile








CurrentlySelected = ()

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
def zoom(zoomVal):
  global Scale
  Scale = Scale*zoomVal
  #grid.canvas.delete("all")
  #drawCanvas(scale = Scale, userX = userX, userY = userY)
  grid.canvas.scale("all", 0,0,zoomVal,zoomVal)
  grid.canvas.config(scrollregion=(0,0,Scale *5000,Scale *5000))
  if zoomVal >= 1:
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
  global BoxSelect
  BoxSelect = False
  if (mode == "Draw"):
    Draw = True
    Log.OutputToLog("set to draw mode")
  elif (mode == "Select"):
    Select = True
    Log.OutputToLog("set to select mode")
  elif (mode == "BoxSelect"):
    BoxSelect = True
    Log.OutputToLog("set to box select mode")
  else:
    print("error setting mode")



#makes canvas
class CanvasMaker(tk.Tk):
    def __init__(self, master):
        
        self.x = self.y = 0
        self.canvas = tk.Canvas(master,  cursor="cross",   scrollregion=(0,0,Scale *5000,Scale *5000))
        self.canvas.place(relx = 0, rely=0, relwidth = 1, relheight = 1)
        

        self.canvas.bind("<ButtonPress-1>", self.on_button_press)
        self.canvas.bind("<B1-Motion>", self.on_move_press)
        self.canvas.bind("<ButtonRelease-1>", self.on_button_release)

        self.canvas.bind("<Left>",  lambda event: self.canvas.xview_scroll(-1, "units"))
        self.canvas.bind("<Right>", lambda event: self.canvas.xview_scroll( 1, "units"))
        self.canvas.bind("<Up>",    lambda event: self.canvas.yview_scroll(-1, "units"))
        self.canvas.bind("<Down>",  lambda event: self.canvas.yview_scroll( 1, "units"))      
        self.canvas.focus_set()

        self.canvas.bind('<MouseWheel>', self.scrollWheel)

        self.canvas.bind("<Delete>", lambda event: DeleteRect())

        self.rect = None
        self.start_x = None
        self.start_y = None
        self.curX = 0
        self.curY = 0
        self.width = 0
        self.height = 0



    def scrollWheel(self,event):
      if (event.delta == -120):
        zoom(1.2)
      elif (event.delta == 120):
        zoom(1/1.2)

    #starts creating rectangle
    def on_button_press(self, event):
        # save mouse drag start position
        self.start_x = self.canvas.canvasx(event.x)
        self.start_y = self.canvas.canvasy(event.y)
        self.canvas.focus_set()

        if (Draw is True):
          # create rectangle if not yet exist and if in draw mode
          #if not self.rect:
          self.rect = self.canvas.create_rectangle(self.x, self.y, 1, 1, fill=Current_Layer_Colour, tags = Current_Layer_Colour)
          #print ( self.canvas.itemcget(self.rect, "tags"))
          #self.checkTags(self.rect)

        elif(Select is True):
          #find closest rectangle to mouse click if in select mode
          self.item = self.canvas.find_overlapping(self.start_x, self.start_y, self.start_x+1, self.start_y+1)
          if (self.item != ()):
            SetCurrentlySelected(self.item)
          else:
            SetCurrentlySelected((0,))
          
        elif (BoxSelect is True):
          self.box = self.canvas.create_rectangle(self.x, self.y,1,1, fill = "" , outline = "red")

          

    #continually draws frames while mouse is being dragged
    def on_move_press(self, event):
        self.curX = self.canvas.canvasx(event.x)
        self.curY = self.canvas.canvasy(event.y)
        if (Draw is True):
          # expand rectangle as you drag the mouse
          self.canvas.coords(self.rect, self.start_x, self.start_y, self.curX, self.curY)
          Log.OutputToDimmensions(self.rect, self.start_x, self.start_y, self.curX - self.start_x, self.curY - self.start_y)

        elif(Select is True and self.item != ()):
          x0,y0,x1,y1 = self.canvas.coords(self.item)
          self.width = x1 - x0
          self.height = y1 - y0
          self.canvas.coords(self.item, self.curX, self.curY, self.curX + self.width, self.curY + self.height)
          Log.OutputToDimmensions(self.item[0], self.curX, self.curY, int(self.width), int(self.height))

        elif (BoxSelect is True):
          self.canvas.coords(self.box, self.start_x, self.start_y, self.curX, self.curY)
          
      


    #gets start and final coords of rectangle drawn and saves to list
    def on_button_release(self, event):
        if(Draw is True):
          SaveObjectData(self.rect, self.start_x , self.start_y , self.curX , self.curY)
          #print (self.rect)

        elif(Select is True and self.item != ()):
          SaveObjectData(self.item[0], self.curX, self.curY, self.curX + self.width, self.curY + self.height)
          Log.OutputToLog("rectangle " + str(self.item[0]) + " has been moved")

        elif (BoxSelect is True):
          self.canvas.delete(self.box)
          Selected = self.canvas.find_overlapping(self.start_x, self.start_y, self.curX, self.curY)
          Log.OutputToLog("rectangles " + str(Selected) + " have been selected.")
          SetCurrentlySelected(Selected)





    def checkTags(self, rect):
      for i in range(1,rect+1):
        print ( "item " + str(i) + " is " + self.canvas.itemcget(i, "tags"))


def SetCurrentlySelected(values):
  global CurrentlySelected
  CurrentlySelected = values
  for i in objList:
    if i[0] in CurrentlySelected:
      grid.canvas.itemconfig(i[0], outline = "red")
    else:
      grid.canvas.itemconfig(i[0], outline = "black")

def SaveObjectData(rect, start_x , start_y , curX , curY):
  global objCount
  for line in objList:
    if (line[0] == rect):
      objList.remove(line)
      #grid.canvas.delete(line[0])
  global CurrentlySelected
  CurrentlySelected = (rect)
  

  obj_data = [rect , Current_Layer_Colour , (start_x+userX)/Scale , (start_y+userY)/Scale , (curX+userX)/Scale , (curY+userY)/Scale ]
  objCount = objCount + 1
  #print(obj_data)
  #print(objCount)
  objList.append(obj_data)

#creates canvas
def CreateCanvas(root, scale=1):
  global objList
  objList = []
  Set_Current_Layer_Colour("white")
  
  canvasFrame = tk.Frame(root)
  canvasFrame.place(relx = 0.1, rely=0.15, relwidth = 0.9, relheight = 0.73)

  global grid
  grid = CanvasMaker(canvasFrame)
  grid.canvas.delete("all")

  hbar=tk.Scrollbar(canvasFrame,orient="horizontal")
  hbar.pack(side="bottom",fill= "x")
  hbar.config(command=grid.canvas.xview)
  vbar=tk.Scrollbar(canvasFrame,orient="vertical")
  vbar.pack(side="right",fill="y")
  vbar.config(command=grid.canvas.yview)
  grid.canvas.config(xscrollcommand=hbar.set, yscrollcommand=vbar.set)



    # Draws canvas from current values
def drawCanvas(scale, userX, userY):
    for line in objList:
        grid.rect = grid.canvas.create_rectangle((line[2] + userX)*scale, (line[3] + userY)*scale, (line[4] + userX)*scale, (line[5] + userY)*scale, fill = line[1])



def DeleteRect():
  if type(CurrentlySelected) is tuple:
    for i in CurrentlySelected:
      grid.canvas.delete(i)
      Log.OutputToLog("rectangle " + str(CurrentlySelected) + " has been deleted")
  else:
    grid.canvas.delete(CurrentlySelected)
