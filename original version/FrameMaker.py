#imports necassary scripts
import tkinter as tk 
import DragAndDropFrames as DnDF 
import Setup_Palette
import Log
import ICLP_Canvas

#makes frame and buttons when called from other script
class MakeFrameAndButtons():
	def __init__ (self, master, name, relx, rely, relwidth, relheight, rows, columns, buttondict, *args, **kwargs):
		#assigns all class parameters to the instance version of itself
		self.master = master
		self.name = name
		self.relx = relx
		self.rely = rely
		self.relwidth = relwidth
		self.relheight = relheight
		self.columns = columns
		self.rows = rows
		self.buttondict = buttondict
		self.MakeFrame()
		self.MakeButtons()

	def MakeFrame(self):
		#makes the frame with the parameters given to the class call
		self.name = DnDF.DnDFrame(self.master, bg = Setup_Palette.FRAME_COLOUR, highlightbackground = Setup_Palette.FRAME_BORDER_COLOUR, highlightthickness=5)
		self.name.place(relx = self.relx, rely = self.rely, relwidth = self.relwidth, relheight = self.relheight)

	def MakeButtons(self):
		#makes the buttons from the dictionary thats passed into the class 
		for key in self.buttondict:
			button = tk.Button(self.name, text = key, bg = Setup_Palette.BUTTON_COLOUR, fg = Setup_Palette.BUTTON_TEXT_COLOUR, bd = Setup_Palette.BUTTON_BORDER_SIZE, command =  self.buttondict[key][0])
			button.place(relx = self.buttondict[key][1]/self.columns , rely = self.buttondict[key][2]/self.rows, relwidth = 1/self.columns, relheight = 1/self.rows)
			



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


"#Move#" : (lambda: ICLP_Canvas.setMode("Move"), 0,2),
"#Select#" : (lambda: ICLP_Canvas.setMode("Select"), 1,2),

"#Draw#" : (lambda: ICLP_Canvas.setMode("Draw"), 2,2),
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

def createToolsFrame(root):
	MakeFrameAndButtons(root, "ToolsFrame", 0,0,1,0.15,3,17,ToolFrameButtonDict)
	Log.OutputToLog("Tools Frame Created")

#temp function for file and edit menu buttons. used to test if buttons are working if specific function isnt setup yet
def Function():
	Log.OutputToLog("This Function Is Still Being Setup")