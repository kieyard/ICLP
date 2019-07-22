#imports necassary scripts
import tkinter as tk
import tkinter.messagebox 
import ICLP_Canvas
import Save_and_Open
import Menus
import Log
import Setup_Palette
import DragAndDropFrames as DnDF
import Layer_Management as LM 
import FrameMaker as FM


#used to zoom in and out on the canvas
Scale = 1

#appends event to a list of events that have occured so they can be undone with 'Undo' later on 
def AppendHistoryLog(func):
	HistoryLog = open('HistoryLog.txt','a')
	HistoryLog.write(func + '\n')
	HistoryLog.close()
	print("entry has been added")
	

#goes through HistoryLog and undos the last event appended 
def Undo():
	pass

#temp function for file and edit menu buttons. used to test if buttons are working if specific function isnt setup yet
def function():
	print("i did a function")


		
#used to zoom in and out of canvas 
def zoom(dir):
	global Scale
	Scale = Scale*(1.2**dir)
	ICLP_Canvas.CreateCanvas(root, Scale)
	ICLP_Canvas.drawCanvas(scale = Scale, userX = 0, userY = 0)
	if dir == 1:
		Log.OutputToLog("Zoom In")
	else:
		Log.OutputToLog("Zoom Out")


#used to update frame colours when chnaged in menu>setup>palette
def RefreshFrames():
	CreateColourFrame()


#this dict is passed into the FrameMaker script via the 'createBlankFrame' Function so the Blank frame and all its buttons gets created
BlankFrameButtonDict = {}

def CreateBlankFrame():
	FM.MakeFrameAndButtons(root, "BlankFrame", 0, 0.1, 0.1,0.4,1,1,BlankFrameButtonDict)
	Log.OutputToLog("Blank Frame Created")



#this dict is passed into the FrameMaker script via the 'createColourFrame' Function so the colour frame and all its buttons gets created
ColourFrameButtonDict = {
	"Red" : (lambda: ICLP_Canvas.Set_Current_Layer_Colour(2),0,0),
	"blue" : (lambda: ICLP_Canvas.Set_Current_Layer_Colour(1),1,0),
	"green" : (lambda: ICLP_Canvas.Set_Current_Layer_Colour(3),0,1),
	"white" : (lambda: ICLP_Canvas.Set_Current_Layer_Colour(0),1,1)
}

def CreateColourFrame():
	FM.MakeFrameAndButtons(root, "ColourFrame", 0, 0.1, 0.1,0.4,8,2,ColourFrameButtonDict)
	Log.OutputToLog("Colour Frame Created")
	


#this dict is passed into the FrameMaker script via the 'createToolsFrame' Function so the tool frame and all its buttons gets created
ToolFrameButtonDict = {
"Colour Frame" : (CreateColourFrame,0,0),
"Blank Frame" : (CreateBlankFrame,0,1),
"Clear Canvas" : (lambda: ICLP_Canvas.CreateCanvas(root, Scale),1,0),
"+" : (lambda: zoom(1),1,1),
"-" : (lambda: zoom(-1),2,1),
"load file" : (lambda: Save_and_Open.LoadFile("testfile", "Layer_2_Cell_Locations"),2,0)
}

def createToolsFrame():
	FM.MakeFrameAndButtons(root, "ToolsFrame", 0,0,1,0.1,2,10,ToolFrameButtonDict)
	Log.OutputToLog("Tools Frame Created")






#runs the functions and sets up the program
if (__name__=="__main__"):
	#gets frame size and colour info from setup file
	Setup_Palette.OpenSettings()
	Setup_Palette.AssignSettings()

	#creates program window
	global root
	root = tk.Tk()
	root.title("Intergrated Circuit Layout Program")
	root.config(width = Setup_Palette.ROOT_WIDTH, height = Setup_Palette.ROOT_HEIGHT)
	Menus.MenuSetup(root)

	#calls functions from all the scripts to create all the necassary frames 
	LayerFrame = LM.CreateLayerFrame(root)
	Log.CreateLogFrame(root)
	createToolsFrame()
	CreateColourFrame()

	#creates the main canvas for the program
	ICLP_Canvas.CreateCanvas(root)

	#Loads File
	#Save_and_Open.loadFile()

	#keeps the window open and the program running
	root.mainloop()



