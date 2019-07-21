'''
USEFUL SITES
https://www.tutorialspoint.com/python3/python_gui_programming.htm
https://stackoverflow.com/questions/30023763/how-to-make-an-interactive-2d-grid-in-a-window-in-python
'''
'''
CMD funtion for kieran to call to run program:
python c:/users/kyard/onedrive/documents/GitHub/ICLP/ICLP.py
'''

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

#temp function for file and edit menu buttons
def function():
	print("i did a function")



#used to setup toolFrame and Buttons in ToolFrame
class WindowEditor():

	#def CreateToolsFrame():
	#	ToolsFrame = DnDF.DnDFrame(root, bg = Setup_Palette.FRAME_COLOUR, highlightbackground = Setup_Palette.FRAME_BORDER_COLOUR, highlightthickness=5)
	#	ToolsFrame.place(relx = 0, rely = 0, relwidth = 1, relheight = 0.1)

	#	SelectColourButton = tk.Button(ToolsFrame, text = "Colour Frame", bg = Setup_Palette.BUTTON_COLOUR, fg = "white", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: WindowEditor.CreateColourFrame())
	#	SelectColourButton.place(relx = 0, rely = 0, relwidth = 0.1, relheight = 0.5)

	#	BlankButton = tk.Button(ToolsFrame, text = "Blank Frame", bg = Setup_Palette.BUTTON_COLOUR, fg = "white", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: WindowEditor.CreateBlankFrame())
	#	BlankButton.place(relx = 0, rely = 0.5, relwidth = 0.1, relheight = 0.5)

	#	ClearCanvasButton = tk.Button(ToolsFrame, text = "Clear Canvas", bg = Setup_Palette.BUTTON_COLOUR, fg = "white", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: ICLP_Canvas.CreateCanvas(root, Scale))
	#	ClearCanvasButton.place(relx = 0.1, rely = 0, relwidth = 0.1, relheight = 0.5)		

	#	ZoomInButton = tk.Button(ToolsFrame, text = "+", bg = Setup_Palette.BUTTON_COLOUR, fg = "white", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: WindowEditor.zoom(1))
	#	ZoomInButton.place(relx = 0.1, rely = 0.5, relwidth = 0.05, relheight = 0.5)

	#	ZoomOutButton = tk.Button(ToolsFrame, text = "-", bg = Setup_Palette.BUTTON_COLOUR, fg = "white", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: WindowEditor.zoom(-1))
	#	ZoomOutButton.place(relx = 0.15, rely = 0.5, relwidth = 0.05, relheight = 0.5)

	#	LoadFileButton = tk.Button(ToolsFrame, text = "load file", bg = Setup_Palette.BUTTON_COLOUR, fg = "white", bd = Setup_Palette.BUTTON_BORDER_SIZE, command = lambda: Save_and_Open.LoadFile("testfile", "Layer_2_Cell_Locations"))
	#	LoadFileButton.place(relx = 0.2, rely = 0, relwidth = 0.1, relheight = 0.5)	

	#	Log.OutputToLog("Tools Frame Opened")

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
	

		
		
	def zoom(dir):
		global Scale
		Scale = Scale*(1.2**dir)
		ICLP_Canvas.CreateCanvas(root, Scale)
		if dir == 1:
			WindowEditor.OutputToLog("Zoom In")
		else:
			WindowEditor.OutputToLog("Zoom Out")



def RefreshFrames():
	WindowEditor.CreateColourFrame()

#this dict is passed into the FrameMaker script to make the tool frame which has been commented out of the WindowEditor class
#this dict has errors when the corret corisponding functions are used as it wont allow variables to be passed in :'(
ToolFrameButtonDict = {
"Colour Frame" : (WindowEditor.CreateColourFrame,0,0),
"Blank Frame" : (WindowEditor.CreateBlankFrame,0,1),
"Clear Canvas" : (function,1,0),############################ IM BROKEN :'(   ################
"+" : (WindowEditor.zoom,1,1),############################ IM BROKEN :'(   ################
"-" : (WindowEditor.zoom,2,1),########################### IM BROKEN :'(   ################
"load file" : (function,2,0)########################### IM BROKEN :'(   ################
}

#runs the functions and sets up the program
if (__name__=="__main__"):
	Setup_Palette.OpenSettings()
	Setup_Palette.AssignSettings()
	global root
	root = tk.Tk()
	root.title("Intergrated Circuit Layout Program")
	root.config(width = Setup_Palette.ROOT_WIDTH, height = Setup_Palette.ROOT_HEIGHT)
	Menus.MenuSetup(root)

	
	LayerFrame = LM.CreateLayerFrame(root)
	#LM.CreateLayerList(LayerFrame)
	Log.CreateLogFrame(root)
	#WindowEditor.CreateToolsFrame()
	FM.MakeFrameAndButtons(root, "ToolsFrame", 0,0,1,0.1,2,10,ToolFrameButtonDict)
	WindowEditor.CreateColourFrame()

	ICLP_Canvas.CreateCanvas(root)

	root.mainloop()



