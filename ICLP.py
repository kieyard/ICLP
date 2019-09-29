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
	FM.createToolsFrame(root)

	#creates the main canvas for the program
	ICLP_Canvas.setMode("Draw")
	ICLP_Canvas.CreateCanvas(root)

	#keeps the window open and the program running
	root.mainloop()
