'''
CMD funtion for kieran to call to run program:
python c:/users/kyard/onedrive/documents/GitHub/ICLP/ICLP.py
'''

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



#used to setup toolFrame and Buttons in ToolFrame
class WindowEditor():

	def CreateBlankFrame():
		BlankFrame = DnDF.DnDFrame(root, bg = Setup_Palette.FRAME_COLOUR, highlightbackground = Setup_Palette.FRAME_BORDER_COLOUR, highlightthickness=5)
		BlankFrame.place(relx = 0, rely = 0.1, relwidth = 0.1, relheight = 0.4)	
		
		Log.OutputToLog("Blank Frame Opened")

	def CreateColourFrame():
		global root
		global ColourFrame
		ColourFrame = DnDF.DnDFrame(root, bg = Setup_Palette.FRAME_COLOUR, highlightbackground = Setup_Palette.FRAME_BORDER_COLOUR, highlightthickness=5)
		ColourFrame.place(relx = 0, rely = 0.1, relwidth = 0.1, relheight = 0.4)
		
		RedButton = tk.Button(ColourFrame, text="Red", bg = Setup_Palette.BUTTON_COLOUR, fg = "red", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: ICLP_Canvas.Set_Current_Layer_Colour(2))
		RedButton.place(relx = 0 , rely = 0, relwidth = 0.5, relheight = 0.1)
		
		BlueButton = tk.Button(ColourFrame, text="Blue", bg = Setup_Palette.BUTTON_COLOUR, fg = "blue", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: ICLP_Canvas.Set_Current_Layer_Colour(1))
		BlueButton.place(relx = 0.5, rely = 0, relwidth = 0.5, relheight = 0.1)
		
		GreenButton = tk.Button(ColourFrame, text="Green", bg = Setup_Palette.BUTTON_COLOUR, fg = "green", bd = Setup_Palette.BUTTON_BORDER_SIZE,command = lambda: ICLP_Canvas.Set_Current_Layer_Colour(3))
		GreenButton.place(relx = 0, rely = 0.1, relwidth = 0.5, relheight = 0.1)
		
		WhiteButton = tk.Button(ColourFrame, text="White", bg = Setup_Palette.BUTTON_COLOUR, fg = "white", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: ICLP_Canvas.Set_Current_Layer_Colour(0))
		WhiteButton.place(relx = 0.5, rely = 0.1, relwidth = 0.5, relheight = 0.1)

		Log.OutputToLog("Colour Frame Opened")
	

		
	#used to zoom in and out of canvas 
	def zoom(dir):
		global Scale
		Scale = Scale*(1.2**dir)
		ICLP_Canvas.CreateCanvas(root, Scale)
		if dir == 1:
			Log.OutputToLog("Zoom In")
		else:
			Log.OutputToLog("Zoom Out")


#used to update frame colours when chnaged in menu>setup>palette
def RefreshFrames():
	WindowEditor.CreateColourFrame()

#this dict is passed into the FrameMaker script to make the tool frame which has been commented out of the WindowEditor class
#this dict has errors when the corret corisponding functions are used as it wont allow variables to be passed in :'(
ToolFrameButtonDict = {
"Colour Frame" : (WindowEditor.CreateColourFrame,0,0),
"Blank Frame" : (WindowEditor.CreateBlankFrame,0,1),
"Clear Canvas" : (function,1,0),####################### IM BROKEN :'(   ################## ICLP_Canvas.CreateCanvas(root, Scale)
"+" : (WindowEditor.zoom,1,1),######################### IM BROKEN :'(   ################## WindowEditor.zoom(1)
"-" : (WindowEditor.zoom,2,1),######################### IM BROKEN :'(   ################## WindowEditor.zoom(-1)
"load file" : (function,2,0)########################### IM BROKEN :'(   ################## Save_and_Open.LoadFile("testfile", "Layer_2_Cell_Locations")
}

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
	FM.MakeFrameAndButtons(root, "ToolsFrame", 0,0,1,0.1,2,10,ToolFrameButtonDict)
	WindowEditor.CreateColourFrame()

	#creates the main canvas for the program
	ICLP_Canvas.CreateCanvas(root)

	#Loads File
	#Save_and_Open.loadFile()

	#keeps the window open and the program running
	root.mainloop()



