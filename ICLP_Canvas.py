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

isMoving = True


#used to zoom in and out of canvas 
def zoom(zoomVal):
  global Scale
  Scale = Scale*zoomVal
  canvas.scale("all", 0,0,zoomVal,zoomVal)
  canvas.config(scrollregion=(0,0,Scale *5000,Scale *5000))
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
  global Move
  Move = False
  global Select
  Select = False
  if (mode == "Draw"):
    Draw = True
    Log.OutputToLog("set to Draw mode")
  elif (mode == "Move"):
    Move = True
    Log.OutputToLog("set to Move mode")
  elif (mode == "Select"):
    Select = True
    Log.OutputToLog("set to Select mode")
  else:
    print("error setting mode")

#creates canvas
def CreateCanvas(root, scale=1):
  global objList
  objList = []
  Set_Current_Layer_Colour("white")
  
  #make frame for canvas
  canvasFrame = tk.Frame(root)
  canvasFrame.place(relx = 0.1, rely=0.15, relwidth = 0.9, relheight = 0.73)

  #make canvas
  global canvas
  canvas = tk.Canvas(canvasFrame,  cursor="cross",   scrollregion=(0,0,Scale *5000,Scale *5000))
  canvas.place(relx = 0, rely=0, relwidth = 1, relheight = 1)
  
  canvas.focus_set()
  
  canvas.bind("<ButtonPress-1>", lambda event: onButton(event))
  canvas.bind("<B1-Motion>", lambda event: onMove(event))
  canvas.bind("<ButtonRelease-1>", lambda event: onRelease(event))

  canvas.bind('<Left>',  lambda event: canvas.xview_scroll(-1, "units"))
  canvas.bind('<Right>', lambda event: canvas.xview_scroll( 1, "units"))
  canvas.bind('<Up>',    lambda event: canvas.yview_scroll(-1, "units"))
  canvas.bind('<Down>',  lambda event: canvas.yview_scroll( 1, "units"))      
  

  canvas.bind('<Control-MouseWheel>', lambda event: scrollWheel(event))
  canvas.bind('<MouseWheel>',lambda event: canvas.yview_scroll(int(-1*(event.delta/120)), "units"))

  canvas.bind("<Delete>", lambda event: DeleteRect())

  

  #set canvas scroll bars
  hbar=tk.Scrollbar(canvasFrame,orient="horizontal")
  hbar.pack(side="bottom",fill= "x")
  hbar.config(command=canvas.xview)
  
  vbar=tk.Scrollbar(canvasFrame,orient="vertical")
  vbar.pack(side="right",fill="y")
  vbar.config(command=canvas.yview)

  canvas.config(xscrollcommand=hbar.set, yscrollcommand=vbar.set)

def scrollWheel(event):
  if (event.delta == -120):
    zoom(1.2)
  elif (event.delta == 120):
    zoom(1/1.2)
    
def onButton(event):
  #print(event)
  global start_x
  global start_y
  start_x = event.x
  start_y = event.y

  if (Draw is True):
    global rect
    rect = canvas.create_rectangle(start_x, start_y, start_x + 1, start_y + 1, fill=Current_Layer_Colour, tags = Current_Layer_Colour)

  elif(Move is True):
    setIsMoving(0)
    moveRect(start_x, start_y, start_x, start_y)

  elif (Select is True):
    global box
    box = canvas.create_rectangle(start_x, start_y, start_x + 1, start_y + 1, fill = "" , outline = "red")

def onMove(event):
  global curX
  global curY
  curX = event.x
  curY = event.y

  if (Draw is True):
    # expand rectangle as you drag the mouse
    canvas.coords(rect, start_x, start_y, curX, curY)
    Log.OutputToDimmensions(rect, start_x, start_y, curX - start_x, curY - start_y)

  elif(Move is True):
    moveRect(start_x,start_y, curX, curY)
    setIsMoving(1)


  elif (Select is True):
    canvas.coords(box, start_x, start_y, curX, curY)

def onRelease(event):
  if(Draw is True):
    SaveObjectData(rect, start_x , start_y , curX , curY)

  #elif(Move is True):
   #SaveObjectData(, self.curX, self.curY, self.curX + self.width, self.curY + self.height)
    #Log.OutputToLog("rectangle " + str(self.item[0]) + " has been moved")

  elif (Select is True):
    canvas.delete(box)
    Selected = canvas.find_overlapping(start_x, start_y, curX, curY)
    Log.OutputToLog("rectangles " + str(Selected) + " have been selected.")
    SetCurrentlySelected(Selected)

def setIsMoving(truth):
  global isMoving
  if truth == 0:
    isMoving = False
  else:
    isMoving = True

def moveRect(start_x, start_y, curX, curY):
  global CurrentlySelected
  for i in CurrentlySelected:
    #print(i)
    x0,y0,x1,y1 = canvas.coords(i)

    global isMoving
    if isMoving == False:
      
      global x_offset
      global y_offset
      x_offset = start_x - x0
      y_offset = start_y - y0

    global width
    global height
    width = x1 - x0
    height = y1 - y0
   
    canvas.coords(i, curX - x_offset, curY - y_offset, curX + width - x_offset, curY + height - y_offset)
    #Log.OutputToDimmensions(self.i[0], self.curX, self.curY, int(self.width), int(self.height))

def SetCurrentlySelected(values):
  global CurrentlySelected
  CurrentlySelected = values
  for i in objList:
    if i[0] in CurrentlySelected:
      canvas.itemconfig(i[0], outline = "red")
    else:
      canvas.itemconfig(i[0], outline = "black")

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
