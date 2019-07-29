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
def Function():
	Log.OutputToLog("This Function Is Still Being Setup")


		
#used to update frame colours when chnaged in menu>setup>palette
def RefreshFrames():
	CreateColourFrame()
	


#this dict is passed into the FrameMaker script via the 'createToolsFrame' Function so the tool frame and all its buttons gets created
ToolFrameButtonDict = {
"#New#" : (lambda: ICLP_Canvas.CreateCanvas(root),0,0),
"#Open#" : (lambda: Save_and_Open.LoadFile("testfile", "Layer_2_Cell_Locations"),1,0),
"Save" : (lambda: Function(), 2,0),
"Print" : (lambda: Function(), 3,0),

"Cut" : (lambda: Function(), 4,0),
"Copy" : (lambda: Function(), 5,0),
"Paste" : (lambda: Function(), 6,0),

"Undo" : (lambda: Function(), 7,0),
"Redo" : (lambda: Function(), 8,0),

"Duplicate" : (lambda: Function(), 9,0),
"Rotate" : (lambda: Function(), 10,0),
"Flip H" : (lambda: Function(), 11,0),
"Flip V" : (lambda: Function(), 12,0),
"Nibble" : (lambda: Function(), 13,0),
"Slice H" : (lambda: Function(), 14,0),
"Slice V" : (lambda: Function(), 15,0),


"Edit Object" : (lambda: Function(), 0,1),
"Push Into" : (lambda: Function(), 1,1),
"Pop Out" : (lambda: Function(), 2,1),
"Find" : (lambda: Function(), 3,1),

"Cell Browser" : (lambda: Function(), 4,1),
"#Zoom In#" : (lambda: ICLP_Canvas.zoom(1.2),5,1),
"#Zoom Out#" : (lambda: ICLP_Canvas.zoom(1/1.2),6,1),
"Show/Hide Insides" : (lambda: Function(), 7,1),

"Open Cell" : (lambda: Function(), 8,1),
"Copy Cell" : (lambda: Function(), 9,1),

"DRC" : (lambda: Function(), 10,1),
"DRC Box" : (lambda: Function(), 11,1),
"SPR" : (lambda: Function(), 12,1),
"Extract" : (lambda: Function(), 13,1),
"Cross Section" : (lambda: Function(), 14,1),

"User Guide" : (lambda: Function(), 15,1),


"#Select#" : (lambda: ICLP_Canvas.setMode("Select"), 0,2),
"#BoxSelect#" : (lambda: ICLP_Canvas.setMode("BoxSelect"), 1,2),

"#Rectangle#" : (lambda: ICLP_Canvas.setMode("Draw"), 2,2),
"Poly 90 Deg" : (lambda: Function(), 3,2), 
"Poly 45 Deg" : (lambda: Function(), 4,2),
"Poly All Angle" : (lambda: Function(), 5,2),

"Wire 90 Deg" : (lambda: Function(), 6,2),
"Wire 45 Deg" : (lambda: Function(), 7,2),
"Wire All Angle" : (lambda: Function(), 8,2),

"Circle" : (lambda: Function(), 9,2),
"Arc" : (lambda: Function(), 10,2),
"Torus" : (lambda: Function(), 11,2),

"Port" : (lambda: Function(), 12,2),

"Ruler 90 Deg" : (lambda: Function(), 13,2),
"Ruler 45 Deg" : (lambda: Function(), 14,2),
"Ruler All Angle" : (lambda: Function(), 15,2),

"Instance" : (lambda: Function(), 16,2)
}

def createToolsFrame():
	FM.MakeFrameAndButtons(root, "ToolsFrame", 0,0,1,0.15,3,17,ToolFrameButtonDict)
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

	#creates the main canvas for the program
	ICLP_Canvas.setMode("Draw")
	ICLP_Canvas.CreateCanvas(root)

	#Loads File
	#Save_and_Open.loadFile()

	#keeps the window open and the program running
	root.mainloop()
